//! The service of Windows: `install` copies the program, sets the service up or
//! updates it, `uninstall` removes both and leaves the data.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use acta_platform::config::Config;
use acta_platform::{Error, Result, settings_file, version};
use acta_rules::i18n::Text;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use windows_service::service::{
    Service, ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept,
    ServiceErrorControl, ServiceExitCode, ServiceFailureActions, ServiceFailureResetPeriod, ServiceInfo,
    ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult, ServiceStatusHandle};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

use crate::commands::log_to_files;
use crate::console::say;
use crate::port::{Answers, who_answers};
use crate::{port_taken, serve};

const NAME: &str = "ActaTempus";
/// An account of its own that Windows makes for the service: no password, no
/// rights but those given here.
const ACCOUNT: &str = r"NT SERVICE\ActaTempus";
const PROGRAM: &str = "acta-tempus.exe";
const LINK: &str = "ActaTempus.url";

const ACCESS_DENIED: i32 = 5;
const NO_SUCH_SERVICE: i32 = 1060;
const ALREADY_STOPPED: i32 = 1062;

/// How long a start or a stop may take; longer than open requests get.
const PATIENCE: Duration = Duration::from_secs(60);

// ── Running ─────────────────────────────────────────────────────────────────

define_windows_service!(service_entry, service_main);

/// Called by Windows when it starts the service.
pub fn run() -> Result<()> {
    service_dispatcher::start(NAME, service_entry).map_err(|_| {
        Error::invalid(Text::fixed(say(
            "„service“ ruft Windows selbst auf. Einrichten mit: acta-tempus install",
            "Windows itself calls “service”. Set it up with: acta-tempus install",
        )))
    })
}

fn service_main(_: Vec<OsString>) {
    // Nobody sees an error here before the log is open; the service ends as failed.
    let _ = as_service();
}

fn as_service() -> Result<()> {
    let (stop, stopped) = oneshot::channel();
    let mut stop = Some(stop);
    // The handler is called again and again, a channel closes once.
    let stop = std::sync::Mutex::new(move || stop.take().map(|stop| stop.send(())));
    let status = service_control_handler::register(NAME, move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            if let Ok(mut stop) = stop.lock() {
                stop();
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;
    report(status, ServiceState::StartPending, true)?;
    let done = work(status, async move {
        let _ = stopped.await;
        // Windows waits for this before it calls the service hung.
        let _ = report(status, ServiceState::StopPending, true);
    });
    if let Err(e) = &done {
        tracing::error!(error = %e, "stopped");
    }
    report(status, ServiceState::Stopped, done.is_ok())?;
    done
}

fn work(status: ServiceStatusHandle, stopped: impl Future<Output = ()> + Send + 'static) -> Result<()> {
    let config = Config::load()?;
    log_to_files(&config)?;
    Runtime::new()?.block_on(serve(config, stopped, || {
        if let Err(e) = report(status, ServiceState::Running, true) {
            tracing::error!(error = %e, "Windows was not told that the service runs");
        }
    }))
}

fn report(status: ServiceStatusHandle, state: ServiceState, well: bool) -> windows_service::Result<()> {
    let running = state == ServiceState::Running;
    let pending = matches!(state, ServiceState::StartPending | ServiceState::StopPending);
    status.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        // Anything but zero counts as a failure, and Windows starts it again.
        exit_code: if well { ServiceExitCode::Win32(0) } else { ServiceExitCode::ServiceSpecific(1) },
        checkpoint: 0,
        wait_hint: if pending { PATIENCE } else { Duration::ZERO },
        process_id: None,
    })
}

// ── Setting up ──────────────────────────────────────────────────────────────

struct Options {
    port: Option<u16>,
    network: bool,
}

impl Options {
    fn read(arguments: &[String]) -> Result<Self> {
        let mut options = Self { port: None, network: false };
        let mut arguments = arguments.iter();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--network" => options.network = true,
                "--port" => {
                    let port = arguments.next().and_then(|n| n.parse().ok()).filter(|n| *n > 0);
                    options.port = Some(port.ok_or_else(|| Error::invalid(Text::same("--port <1-65535>")))?);
                }
                other => return Err(Error::invalid(Text::fixed(format!("unknown option {other:?}")))),
            }
        }
        Ok(options)
    }
}

/// Where Windows wants programs, their data and the start menu of everybody.
struct Places {
    program: PathBuf,
    data: PathBuf,
    menu: PathBuf,
}

impl Places {
    fn of_this_computer() -> Result<Self> {
        let root = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .ok_or_else(|| Error::invalid(Text::fixed(format!("%{name}%?"))))
        };
        let data = root("ProgramData")?;
        Ok(Self {
            program: root("ProgramFiles")?.join(NAME),
            menu: data.join(r"Microsoft\Windows\Start Menu\Programs"),
            data: data.join(NAME),
        })
    }
}

/// The address of the installed service, when this is its program.
pub fn address() -> Option<String> {
    let link = std::env::current_exe().ok()?.with_file_name(LINK);
    let text = std::fs::read_to_string(link).ok()?;
    text.lines().find_map(|line| line.strip_prefix("URL=")).map(str::to_owned)
}

pub fn install(arguments: &[String]) -> Result<()> {
    let options = Options::read(arguments)?;
    let places = Places::of_this_computer()?;
    let manager = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
    let runtime = Runtime::new()?;

    let old = find(&manager, ServiceAccess::ALL_ACCESS)?;
    let was_running = old.as_ref().map_or(Ok(false), stop)?;
    let settings = settings_file::read(&places.data)?;
    let before = settings.get("PORT").and_then(|port| port.parse().ok()).unwrap_or(3000);
    let port = options.port.unwrap_or(before);
    if runtime.block_on(who_answers(port)) != Answers::Nobody {
        // Nothing has changed: the installed one goes on as before.
        if let Some(old) = old.filter(|_| was_running) {
            old.start::<&str>(&[])?;
        }
        return Err(Error::invalid(Text::fixed(port_taken(port))));
    }
    let network = options.network || settings.get("HOST").is_some_and(|host| host == "0.0.0.0");
    let number = port.to_string();
    let mut values = vec![];
    if options.port.is_some() {
        values.push(("PORT", number.as_str()));
    }
    if options.network {
        values.push(("HOST", "0.0.0.0"));
    }
    // The days are those of this computer, from the first start on.
    let zone = jiff::tz::TimeZone::system();
    if let Some(zone) = zone.iana_name()
        && !settings.contains_key("TZ")
    {
        values.push(("TZ", zone));
    }
    settings_file::set(&places.data, &values)?;

    let program = copy_program(&places.program)?;
    let service = set_up(&manager, old, &program)?;
    only_for_the_service(&places.data)?;
    // The port or the network may be another than before.
    close_firewall();
    if network {
        open_firewall(&program, port)?;
    }
    let address = format!("http://localhost:{port}");
    for folder in [&places.program, &places.menu] {
        std::fs::write(folder.join(LINK), format!("[InternetShortcut]\r\nURL={address}\r\n"))?;
    }
    service.start::<&str>(&[])?;
    wait_for(&service, ServiceState::Running, &places.data)?;

    println!("ActaTempus {}: {address}", version());
    println!("{} {}", say("Programm:", "Program:"), places.program.display());
    println!("{} {}", say("Daten:", "Data:"), places.data.display());
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let places = Places::of_this_computer()?;
    let manager = manager(ServiceManagerAccess::CONNECT)?;
    if let Some(service) = find(&manager, ServiceAccess::ALL_ACCESS)? {
        stop(&service)?;
        service.delete()?;
    }
    close_firewall();
    let _ = std::fs::remove_file(places.menu.join(LINK));
    remove_program(&places.program)?;
    println!("{}", say("ActaTempus ist entfernt.", "ActaTempus is removed."));
    println!("{} {}", say("Die Daten sind noch da:", "The data is still there:"), places.data.display());
    Ok(())
}

fn manager(access: ServiceManagerAccess) -> Result<ServiceManager> {
    ServiceManager::local_computer(None::<&str>, access)
        .map_err(|e| if code(&e) == Some(ACCESS_DENIED) { not_an_administrator() } else { Error::from(e) })
}

fn not_an_administrator() -> Error {
    Error::invalid(Text::fixed(say(
        "Dafür braucht es Administratorrechte: Rechtsklick auf „Terminal“ im Startmenü, „Als \
         Administrator ausführen“, und dort noch einmal.",
        "This needs the rights of an administrator: right-click “Terminal” in the start menu, “Run as \
         administrator”, and again from there.",
    )))
}

fn code(e: &windows_service::Error) -> Option<i32> {
    match e {
        windows_service::Error::Winapi(e) => e.raw_os_error(),
        _ => None,
    }
}

fn find(manager: &ServiceManager, access: ServiceAccess) -> Result<Option<Service>> {
    match manager.open_service(NAME, access) {
        Ok(service) => Ok(Some(service)),
        Err(e) if code(&e) == Some(NO_SUCH_SERVICE) => Ok(None),
        Err(e) if code(&e) == Some(ACCESS_DENIED) => Err(not_an_administrator()),
        Err(e) => Err(e.into()),
    }
}

/// Whether it was running.
fn stop(service: &Service) -> Result<bool> {
    match service.stop() {
        Ok(_) => {}
        Err(e) if code(&e) == Some(ALREADY_STOPPED) => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    let until = Instant::now() + PATIENCE;
    while service.query_status()?.current_state != ServiceState::Stopped {
        if Instant::now() > until {
            return Err(Error::invalid(Text::fixed(say(
                "Der Dienst hält nicht an.",
                "The service does not stop.",
            ))));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(true)
}

fn wait_for(service: &Service, state: ServiceState, data: &Path) -> Result<()> {
    let until = Instant::now() + PATIENCE;
    loop {
        let now = service.query_status()?.current_state;
        if now == state {
            return Ok(());
        }
        if now == ServiceState::Stopped || Instant::now() > until {
            let failed = say("Der Dienst startet nicht. Warum, steht in", "The service does not start. See");
            return Err(Error::invalid(Text::fixed(format!("{failed} {}", data.join("logs").display()))));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The program where the service runs it. The file is free a moment after the
/// service has stopped.
fn copy_program(folder: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let (from, to) = (std::env::current_exe()?, folder.join(PROGRAM));
    if to.exists() && from.canonicalize()? == to.canonicalize()? {
        return Ok(to);
    }
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match std::fs::copy(&from, &to) {
            Ok(_) => return Ok(to),
            Err(e) if Instant::now() > until => {
                return Err(Error::invalid(Text::fixed(format!("{}: {e}", to.display()))));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn set_up(manager: &ServiceManager, old: Option<Service>, program: &Path) -> Result<Service> {
    let info = ServiceInfo {
        name: NAME.into(),
        display_name: NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: program.to_owned(),
        launch_arguments: vec!["service".into()],
        dependencies: vec![],
        account_name: Some(ACCOUNT.into()),
        account_password: None,
    };
    let service = match old {
        Some(service) => {
            service.change_config(&info)?;
            service
        }
        None => manager.create_service(&info, ServiceAccess::ALL_ACCESS)?,
    };
    service.set_description(say(
        "Zeiterfassung im Browser. Die Daten liegen in %ProgramData%\\ActaTempus.",
        "Time tracking in the browser. The data is in %ProgramData%\\ActaTempus.",
    ))?;
    // After what Windows needs itself, so that signing in stays fast.
    service.set_delayed_auto_start(true)?;
    let again = |seconds| ServiceAction {
        action_type: ServiceActionType::Restart,
        delay: Duration::from_secs(seconds),
    };
    service.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(24 * 60 * 60)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![again(5), again(30), again(300)]),
    })?;
    service.set_failure_actions_on_non_crash_failures(true)?;
    Ok(service)
}

/// Nobody reads the data but the service, the system and administrators; the
/// groups by their numbers, because their names differ by language.
fn only_for_the_service(data: &Path) -> Result<()> {
    let grants = ["*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F", &format!("{ACCOUNT}:(OI)(CI)M")]
        .map(str::to_owned);
    let mut icacls = Command::new("icacls.exe");
    icacls.arg(data).args(["/inheritance:r", "/grant:r"]).args(grants).arg("/Q");
    succeeded(icacls)?;
    // What was there before gets the same rights. An owner could take them back:
    // everybody may make folders where this one is.
    let mut icacls = Command::new("icacls.exe");
    icacls.arg(data.join("*")).args(["/reset", "/T", "/C", "/Q"]);
    succeeded(icacls)?;
    let mut icacls = Command::new("icacls.exe");
    icacls.arg(data).args(["/setowner", "*S-1-5-32-544", "/T", "/C", "/Q"]);
    succeeded(icacls)
}

/// For the local network, never for a public one.
fn open_firewall(program: &Path, port: u16) -> Result<()> {
    let name = format!("name={NAME}");
    let (port, program) = (format!("localport={port}"), format!("program={}", program.display()));
    firewall(&[
        "add",
        "rule",
        &name,
        "dir=in",
        "action=allow",
        "protocol=TCP",
        &port,
        &program,
        "profile=private,domain",
    ])
}

/// There may be no rule.
fn close_firewall() {
    let _ = firewall(&["delete", "rule", &format!("name={NAME}")]);
}

fn firewall(arguments: &[&str]) -> Result<()> {
    let mut netsh = Command::new("netsh.exe");
    netsh.args(["advfirewall", "firewall"]).args(arguments);
    succeeded(netsh)
}

fn succeeded(mut command: Command) -> Result<()> {
    let done = command.output()?;
    if done.status.success() {
        return Ok(());
    }
    let said = [done.stdout, done.stderr].concat();
    Err(Error::invalid(Text::fixed(format!("{command:?}: {}", String::from_utf8_lossy(&said).trim()))))
}

/// A running program cannot be deleted, but moved: this one goes to the folder
/// for what Windows clears away.
fn remove_program(folder: &Path) -> Result<()> {
    if !folder.exists() {
        return Ok(());
    }
    let program = folder.join(PROGRAM);
    if std::env::current_exe().is_ok_and(|me| me.canonicalize().ok() == program.canonicalize().ok()) {
        let away = std::env::temp_dir().join(format!("acta-tempus-{}.exe", std::process::id()));
        std::fs::rename(&program, away)?;
    }
    std::fs::remove_dir_all(folder)?;
    Ok(())
}
