//! Starting Noctur when the user logs in: a login item on macOS, a scheduled task on Windows, a file
//! in the autostart folder on Linux. The task starts the launcher `<name>-run.exe`, which opens the app with
//! administrator rights.

#[cfg(not(target_os = "linux"))]
use super::elevate::apple_string;
#[cfg(not(target_os = "linux"))]
use super::windows::RENEW_WITH_LOGIN;
use crate::error::Error;
use crate::noctur::Noctur;
#[cfg(not(target_os = "linux"))]
use crate::run::Command;

/// Text as one word of a desktop file's Exec line: in quotes, with a backslash before the signs that mean
/// something there. A backslash is doubled once more for the file itself, and "%" starts a field.
#[cfg(target_os = "linux")]
fn desktop_word(text: &str) -> String {
    let mut word = String::from('"');
    for c in text.chars() {
        match c {
            '\\' => word.push_str(r"\\\\"),
            '"' | '`' | '$' => word.extend([r"\\", &c.to_string()]),
            '%' => word.push_str("%%"),
            _ => word.push(c),
        }
    }
    word.push('"');
    word
}

impl Noctur {
    pub async fn starts_at_login(&self) -> Result<bool, Error> {
        #[cfg(target_os = "linux")]
        return Ok(self.autostart_file().is_some_and(|file| file.exists()));
        #[cfg(not(target_os = "linux"))]
        self.has_login_item().await
    }

    #[cfg(not(target_os = "linux"))]
    async fn has_login_item(&self) -> Result<bool, Error> {
        if cfg!(windows) {
            let name = &self.paths.locations().name;
            return Ok(self.runner.read(Command::new("schtasks.exe", ["/query", "/tn", name])).await.is_ok());
        }
        let names = self.system_events("get the name of every login item").await?;
        Ok(names.trim().split(", ").any(|name| name == self.bundle_name()))
    }

    pub async fn set_start_at_login(&self, on: bool) -> Result<(), Error> {
        #[cfg(target_os = "linux")]
        return self.write_autostart(on);
        #[cfg(not(target_os = "linux"))]
        self.set_login_item(on).await
    }

    /// `~/.config/autostart/<name>.desktop`, where 1.5 has it.
    #[cfg(target_os = "linux")]
    fn autostart_file(&self) -> Option<std::path::PathBuf> {
        let folder = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from);
        let folder = folder.filter(|folder| folder.is_absolute());
        let folder = folder.or_else(|| std::env::home_dir().map(|home| home.join(".config")))?;
        Some(folder.join("autostart").join(format!("{}.desktop", self.paths.locations().name)))
    }

    #[cfg(target_os = "linux")]
    fn write_autostart(&self, on: bool) -> Result<(), Error> {
        let file = self.autostart_file().ok_or_else(|| Error::System("no home folder".into()))?;
        if !self.runner.allows(&format!("start at login {on}: {}", file.display())) {
            return Ok(());
        }
        if !on {
            return Ok(crate::files::remove_if_present(&file)?);
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let program = desktop_word(&self.paths.locations().executable.to_string_lossy());
        let text = format!(
            "[Desktop Entry]\nType=Application\nName=Noctur\nExec={program}\nIcon=noctur\nTerminal=false\n"
        );
        Ok(std::fs::write(file, text)?)
    }

    #[cfg(not(target_os = "linux"))]
    async fn set_login_item(&self, on: bool) -> Result<(), Error> {
        if cfg!(windows) {
            let name = self.paths.locations().name.clone();
            return if on {
                // The app itself makes the task, as administrator (`Tasks::renew`), so that its description
                // never lies where another program of the user could change it.
                let app = self.paths.locations().executable.to_string_lossy();
                self.run_as_administrator(&app, &RENEW_WITH_LOGIN).await?;
                if self.has_login_item().await? {
                    Ok(())
                } else {
                    Err(Error::System("the task that starts Noctur at login was not made".into()))
                }
            } else {
                self.run_as_administrator("schtasks.exe", &["/delete", "/tn", &name, "/f"]).await
            };
        }
        if on == self.starts_at_login().await? {
            return Ok(());
        }
        let action = if on {
            let bundle = apple_string(&self.bundle_path());
            format!("make login item at end with properties {{path:{bundle}, hidden:false}}")
        } else {
            format!("delete login item {}", apple_string(&self.bundle_name()))
        };
        self.system_events(&action).await.map(drop)
    }

    #[cfg(not(target_os = "linux"))]
    async fn system_events(&self, action: &str) -> Result<String, Error> {
        let script = format!("tell application \"System Events\" to {action}");
        // The first time macOS asks the user whether Noctur may do this.
        let command = Command::new("/usr/bin/osascript", ["-e", &script]).limit(None);
        Ok(self.runner.read(command).await?)
    }

    /// "/Applications/Noctur.app" for the executable inside it.
    pub(crate) fn bundle_path(&self) -> String {
        let executable = self.paths.locations().executable.to_string_lossy().into_owned();
        match executable.split_once(".app/") {
            Some((bundle, _)) => format!("{bundle}.app"),
            None => executable,
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn bundle_name(&self) -> String {
        let path = self.bundle_path();
        path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".app").to_owned()
    }
}
