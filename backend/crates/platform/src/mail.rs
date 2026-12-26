//! Mail to people (specs/023): short texts without markup, through the server
//! named in the configuration. Without one there is no mail, and the features
//! that need it are not offered.

use std::time::Duration;

use lettre::message::header::ContentType;
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::config::{Mail as Settings, MailTls};
use crate::{Error, Result};

/// Somebody waits for the answer of the sign-up.
const ANSWER: Duration = Duration::from_secs(15);

#[derive(Clone, Default)]
pub struct Mailer(Way);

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
        Ok(Self(Way::Smtp { server: server.build(), from }))
    }

    /// Whether mail can be sent at all.
    pub fn is_set_up(&self) -> bool {
        !matches!(self.0, Way::None)
    }

    /// Returns when the server has taken the mail over.
    pub async fn send(&self, to: &str, subject: &str, text: String) -> Result<()> {
        match &self.0 {
            Way::None => Err(Error::fault("no mail server is set up")),
            Way::Smtp { server, from } => {
                let mail = Message::builder()
                    .from(from.clone())
                    .to(Mailbox::new(None, to.parse()?))
                    .subject(subject)
                    .header(ContentType::TEXT_PLAIN)
                    .body(text)?;
                server.send(mail).await?;
                Ok(())
            }
            #[cfg(any(test, feature = "testdb"))]
            Way::Kept(outbox) => {
                let mut outbox = outbox.lock().map_err(|_| Error::fault("a test panicked"))?;
                outbox.push((to.to_owned(), subject.to_owned(), text));
                Ok(())
            }
        }
    }

    /// Keeps the mails instead of sending them.
    #[cfg(any(test, feature = "testdb"))]
    pub fn keeping(outbox: &Outbox) -> Self {
        Self(Way::Kept(outbox.clone()))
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
        mailer.send("nora@one.test", "Dein Code", "12345678".into()).await.unwrap();
        let mail = server.await.unwrap();
        for part in
            ["EHLO acta.test", "MAIL FROM:<no-reply@acta.test>", "RCPT TO:<nora@one.test>", "12345678"]
        {
            assert!(mail.contains(part), "{part} in {mail}");
        }
    }
}
