//! Mail to people (docu/mail.md), through the server named in the configuration.
//! Without one there is no mail, and the features that need it are not offered.

use std::sync::Arc;
use std::time::Duration;

use acta_rules::paper::Letter;
use lettre::message::header::{Header, HeaderName, HeaderValue};
use lettre::message::{Mailbox, Message, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use tokio::sync::Notify;

use crate::config::{Mail as Settings, MailTls};
use crate::{Error, Result};

/// Somebody waits for the answer of the sign-up.
const ANSWER: Duration = Duration::from_secs(15);

#[derive(Clone, Default)]
pub struct Mailer {
    way: Way,
    /// Something waits (`outbox.rs`).
    wake: Arc<Notify>,
}

#[derive(Clone, Default)]
enum Way {
    #[default]
    None,
    Smtp {
        server: AsyncSmtpTransport<Tokio1Executor>,
        from: Mailbox,
    },
    #[cfg(any(test, feature = "testdb"))]
    Kept(Outbox),
}

/// What a test would have sent: address, subject, text.
#[cfg(any(test, feature = "testdb"))]
pub type Outbox = std::sync::Arc<std::sync::Mutex<Vec<(String, String, String)>>>;

/// `None` unless it is an address, with or without a name.
pub(crate) fn sender(from: &str) -> Option<Mailbox> {
    from.parse().ok()
}

impl Mailer {
    pub fn new(settings: Option<&Settings>) -> Result<Self> {
        let Some(s) = settings else { return Ok(Self::default()) };
        let from = sender(&s.from).ok_or_else(|| Error::fault("MAIL_FROM is no address"))?;
        let server = match s.tls {
            MailTls::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&s.host)?,
            MailTls::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&s.host)?,
            MailTls::Off => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&s.host),
        };
        let name = ClientId::Domain(from.email.domain().to_owned());
        let mut server = server.port(s.port).timeout(Some(ANSWER)).hello_name(name);
        if let Some((user, password)) = &s.login {
            server = server.credentials(Credentials::new(user.clone(), password.clone()));
        }
        Ok(Self { way: Way::Smtp { server: server.build(), from }, ..Self::default() })
    }

    /// Whether mail can be sent at all.
    pub fn is_set_up(&self) -> bool {
        !matches!(self.way, Way::None)
    }

    /// The mails that wait go out now instead of within a minute.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub(crate) async fn woken(&self) {
        self.wake.notified().await;
    }

    /// Returns when the server has taken the mail over. `id` stays the same when one
    /// is sent again.
    pub async fn send(&self, id: &str, to: &str, letter: &Letter) -> Result<()> {
        match &self.way {
            Way::None => Err(Error::fault("no mail server is set up")),
            Way::Smtp { server, from } => {
                let mail = Message::builder()
                    .from(from.clone())
                    .to(Mailbox::new(None, to.parse()?))
                    .subject(&letter.subject)
                    // Sent once more after a crash, it is still the same mail.
                    .message_id(Some(format!("<{id}@{}>", from.email.domain())))
                    .header(Automatic)
                    .multipart(MultiPart::alternative_plain_html(letter.text.clone(), letter.html.clone()))?;
                server.send(mail).await?;
                Ok(())
            }
            #[cfg(any(test, feature = "testdb"))]
            Way::Kept(outbox) => {
                let mut outbox = outbox.lock().map_err(|_| Error::fault("a test panicked"))?;
                outbox.push((to.to_owned(), letter.subject.clone(), letter.text.clone()));
                Ok(())
            }
        }
    }

    /// Keeps the mails instead of sending them.
    #[cfg(any(test, feature = "testdb"))]
    pub fn keeping(outbox: &Outbox) -> Self {
        Self { way: Way::Kept(outbox.clone()), ..Self::default() }
    }
}

/// Tells mail programs that no person wrote it, so nobody's holiday answers it.
#[derive(Clone)]
struct Automatic;

impl Header for Automatic {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("Auto-Submitted")
    }
    fn parse(_: &str) -> std::result::Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self)
    }
    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), "auto-generated".into())
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    use super::*;

    /// A server that takes one mail.
    async fn one_mail(listener: TcpListener) -> String {
        let (stream, _) = listener.accept().await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        write.write_all(b"220 mx.test\r\n").await.unwrap();
        let (mut mail, mut in_mail) = (String::new(), false);
        while let Ok(Some(line)) = lines.next_line().await {
            mail.push_str(&line);
            mail.push('\n');
            let answer = match line.as_str() {
                "." => {
                    in_mail = false;
                    "250 taken\r\n"
                }
                _ if in_mail => continue,
                "DATA" => {
                    in_mail = true;
                    "354 go on\r\n"
                }
                "QUIT" => break,
                _ => "250 ok\r\n",
            };
            write.write_all(answer.as_bytes()).await.unwrap();
            if answer.contains("taken") {
                break;
            }
        }
        mail
    }

    #[tokio::test]
    async fn a_mail_reaches_the_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let settings = Settings {
            host: "127.0.0.1".into(),
            port: listener.local_addr().unwrap().port(),
            tls: MailTls::Off,
            login: None,
            from: "ActaTempus <no-reply@acta.test>".into(),
        };
        let server = tokio::spawn(one_mail(listener));
        let mailer = Mailer::new(Some(&settings)).unwrap();
        assert!(mailer.is_set_up() && !Mailer::new(None).unwrap().is_set_up());
        let letter =
            Letter { subject: "Dein Code".into(), text: "12345678".into(), html: "<p>12345678</p>".into() };
        mailer.send("mail_1", "nora@one.test", &letter).await.unwrap();
        let mail = server.await.unwrap();
        for part in [
            "EHLO acta.test",
            "MAIL FROM:<no-reply@acta.test>",
            "RCPT TO:<nora@one.test>",
            "Message-ID: <mail_1@acta.test>",
            "Auto-Submitted: auto-generated",
            "text/plain",
            "<p>12345678</p>",
        ] {
            assert!(mail.contains(part), "{part} in {mail}");
        }
    }
}
