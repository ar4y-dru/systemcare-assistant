use super::{valid_package, BTreeMap, BTreeSet, Command, Output};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Apt,
    Dnf,
    Pacman,
    Zypper,
    Apk,
}

pub struct Backend {
    pub manager: Manager,
    path: PathBuf,
}

impl Backend {
    pub fn detect() -> io::Result<Self> {
        if crate::release_value("ID").is_some_and(|id| {
            matches!(
                id.as_str(),
                "opensuse-microos"
                    | "microos"
                    | "opensuse-aeon"
                    | "opensuse-kalpa"
                    | "aeon"
                    | "kalpa"
            )
        }) {
            return Err(io::Error::other(
                "Для этой системы нужен отдельный режим очистки через транзакционные обновления.",
            ));
        }
        let (path, _) = crate::install_tool().ok_or_else(|| {
            io::Error::other("Поддерживаемый пакетный менеджер очистки не найден.")
        })?;
        let manager = match path.file_name().and_then(|name| name.to_str()) {
            Some("apt-get") => Manager::Apt,
            Some("dnf") => Manager::Dnf,
            Some("pacman") => Manager::Pacman,
            Some("zypper") => Manager::Zypper,
            Some("apk") => Manager::Apk,
            _ => {
                return Err(io::Error::other(
                    "Очистка для этого пакетного менеджера недоступна.",
                ))
            }
        };
        if manager == Manager::Dnf
            && !crate::system_tool("dnf5").is_some_and(|dnf5| {
                path.canonicalize()
                    .ok()
                    .zip(dnf5.canonicalize().ok())
                    .is_some_and(|(a, b)| a == b)
            })
        {
            return Err(io::Error::other("Для очистки через DNF нужен DNF5."));
        }
        Ok(Self { manager, path })
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.path);
        command.env("LC_ALL", "C");
        match self.manager {
            Manager::Dnf => {
                command.args(["--disable-repo=*", "--setopt=color=never"]);
            }
            Manager::Zypper => {
                command.args(["--disable-repositories", "--no-refresh"]);
            }
            Manager::Apk => {
                command.arg("--no-network");
            }
            _ => {}
        }
        command
    }

    pub fn removal(&self, packages: &BTreeSet<String>, simulation: bool) -> Command {
        let mut command = self.command();
        match self.manager {
            Manager::Apt => {
                if simulation {
                    command.arg("-s");
                }
                command.args(super::REMOVE_OPTIONS).args(["remove", "--"]);
            }
            Manager::Dnf => {
                if simulation {
                    command.arg("--assumeno");
                }
                command.args(["--setopt=assumeyes=false", "remove", "--no-autoremove"]);
            }
            Manager::Pacman => {
                command.arg("-R");
                if simulation {
                    command.args(["--print", "--print-format", "%n"]);
                }
                command.arg("--");
            }
            Manager::Zypper => {
                if simulation {
                    command.args(["--xmlout", "--non-interactive"]);
                }
                command.args(["remove", "--no-clean-deps"]);
                if simulation {
                    command.arg("--dry-run");
                }
                command.arg("--");
            }
            Manager::Apk => {
                command.arg(if simulation {
                    "--simulate"
                } else {
                    "--interactive"
                });
                command.args(["del", "--"]);
            }
        }
        command.args(packages);
        command
    }

    pub fn plan(&self, packages: &BTreeSet<String>) -> io::Result<BTreeSet<String>> {
        let output = self.removal(packages, true).output()?;
        match self.manager {
            Manager::Apt => super::removals(output),
            Manager::Dnf => dnf_plan(output),
            Manager::Pacman => checked_names(text(&output)?.lines()),
            Manager::Zypper => zypper_plan(text(&output)?.as_ref()),
            Manager::Apk => apk_plan(text(&output)?.as_ref()),
        }
    }

    pub fn installed_sizes(&self) -> BTreeMap<String, u64> {
        let (tool, args): (_, &[&str]) = match self.manager {
            Manager::Apt => (
                "dpkg-query",
                &[
                    "-W",
                    "-f=${binary:Package}\t${Installed-Size}\t${db:Status-Status}\n",
                ],
            ),
            Manager::Dnf | Manager::Zypper => (
                "rpm",
                &[
                    "-qa",
                    "--qf",
                    "%{NAME}\t%{EPOCH}\t%{VERSION}-%{RELEASE}\t%{ARCH}\t%{SIZE}\n",
                ],
            ),
            Manager::Pacman => ("pacman", &["-Qi"]),
            Manager::Apk => {
                let data = std::fs::read_to_string("/lib/apk/db/installed").unwrap_or_default();
                return data
                    .split("\n\n")
                    .filter_map(|entry| {
                        let mut lines = entry.lines();
                        let name = lines.find_map(|line| line.strip_prefix("P:"))?;
                        let size = lines
                            .find_map(|line| line.strip_prefix("I:"))?
                            .parse()
                            .ok()?;
                        Some((name.to_owned(), size))
                    })
                    .collect();
            }
        };
        let Some(listing) = crate::system_tool(tool)
            .and_then(|path| {
                Command::new(path)
                    .env("LC_ALL", "C")
                    .args(args)
                    .output()
                    .ok()
            })
            .filter(|output| output.status.success())
            .and_then(|output| String::from_utf8(output.stdout).ok())
        else {
            return BTreeMap::new();
        };
        if self.manager == Manager::Pacman {
            return listing
                .split("\n\n")
                .filter_map(|entry| {
                    let mut lines = entry.lines();
                    let name = lines
                        .find_map(|line| {
                            line.strip_prefix("Name ")
                                .and_then(|line| line.split_once(':'))
                        })?
                        .1
                        .trim();
                    let size = lines
                        .find_map(|line| {
                            line.strip_prefix("Installed Size")
                                .and_then(|line| line.split_once(':'))
                        })?
                        .1;
                    let (amount, unit) = size.trim().split_once(' ')?;
                    let amount = amount.parse::<f64>().ok()?;
                    let scale = match unit.trim() {
                        "B" => 1.0,
                        "KiB" => 1024.0,
                        "MiB" => 1048576.0,
                        "GiB" => 1073741824.0,
                        "TiB" => 1099511627776.0,
                        _ => return None,
                    };
                    Some((name.to_owned(), (amount * scale) as u64))
                })
                .collect();
        }
        listing
            .lines()
            .filter_map(|line| {
                let fields: Vec<_> = line.split('\t').collect();
                match fields.as_slice() {
                    [name, kib, "installed"] if self.manager == Manager::Apt => Some((
                        (*name).to_owned(),
                        kib.parse::<u64>().ok()?.checked_mul(1024)?,
                    )),
                    [name, epoch, release, arch, bytes] if self.manager != Manager::Apt => {
                        let version = if matches!(*epoch, "(none)" | "0") {
                            (*release).to_owned()
                        } else {
                            format!("{epoch}:{release}")
                        };
                        let id = if self.manager == Manager::Dnf {
                            format!("{name}-{version}.{arch}")
                        } else {
                            format!("{name}.{arch}={version}")
                        };
                        Some((id, bytes.parse().ok()?))
                    }
                    _ => None,
                }
            })
            .collect()
    }

    pub fn unused(&self) -> io::Result<Vec<(String, String)>> {
        let mut command = self.command();
        match self.manager {
            Manager::Apt => {
                return Ok(
                    super::removals(command.args(["-s", "autoremove"]).output()?)?
                        .into_iter()
                        .map(|name| (name.clone(), name))
                        .collect(),
                )
            }
            Manager::Dnf => {
                return self
                    .dnf_query("--unneeded", false)
                    .map(|rows| rows.into_iter().map(|(id, name, _)| (id, name)).collect())
            }
            Manager::Pacman => {
                command.arg("-Qdtq");
            }
            Manager::Zypper => {
                command.args(["--non-interactive", "packages", "--unneeded"]);
            }
            Manager::Apk => {
                let output = command.args(["--simulate", "del"]).output()?;
                return Ok(apk_plan(text(&output)?.as_ref())?
                    .into_iter()
                    .map(|name| (name.clone(), name))
                    .collect());
            }
        }
        let output = command.output()?;
        if self.manager == Manager::Pacman
            && output.status.code() == Some(1)
            && output.stdout.is_empty()
            && String::from_utf8_lossy(&output.stderr)
                .lines()
                .all(|line| line.starts_with("warning: database file for "))
        {
            return Ok(Vec::new());
        }
        let listing = text(&output)?;
        if self.manager == Manager::Zypper {
            let mut packages = Vec::new();
            for line in listing.lines() {
                let fields: Vec<_> = line.split('|').map(str::trim).collect();
                if let ["i", "@System", name, edition, arch] = fields.as_slice() {
                    let id = format!("{name}.{arch}={edition}");
                    if !valid_package(&id) {
                        return Err(unrecognized());
                    }
                    packages.push((id, (*name).to_owned()));
                }
            }
            return Ok(packages);
        }
        Ok(checked_names(listing.lines())?
            .into_iter()
            .map(|name| (name.clone(), name))
            .collect())
    }

    pub fn zypper_kernels(&self) -> io::Result<Option<BTreeSet<String>>> {
        let output = self
            .command()
            .args([
                "--xmlout",
                "--non-interactive",
                "purge-kernels",
                "--dry-run",
            ])
            .output()?;
        let listing = text(&output)?;
        let policy = listing
            .split_once(">Configuration: ")
            .and_then(|(_, rest)| rest.split_once('<'))
            .map(|(value, _)| value.split(',').map(str::trim).collect::<BTreeSet<_>>());
        if !policy.is_some_and(|policy| {
            ["latest", "latest-1", "running"]
                .iter()
                .all(|rule| policy.contains(rule))
        }) {
            return Ok(None);
        }
        let plan = zypper_plan(&listing)?;
        if !plan.iter().all(|id| id.starts_with("kernel-")) {
            return Ok(None);
        }
        Ok(Some(plan))
    }

    pub fn dnf_query(
        &self,
        filter: &str,
        older_only: bool,
    ) -> io::Result<Vec<(String, String, String)>> {
        let mut command = self.command();
        command.args(["repoquery", filter, "--qf", "%{name}\t%{evr}\t%{arch}\n"]);
        if older_only {
            command.arg("--latest-limit=-2");
        }
        let output = command.output()?;
        let listing = text(&output)?;
        listing
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| {
                let fields: Vec<_> = line.split_whitespace().collect();
                let [name, version, arch] = fields.as_slice() else {
                    return Err(unrecognized());
                };
                let id = format!("{name}-{version}.{arch}");
                if !valid_package(&id) {
                    return Err(unrecognized());
                }
                let release = version
                    .split_once(':')
                    .map_or(*version, |(_, release)| release);
                Ok((id, (*name).to_owned(), format!("{release}.{arch}")))
            })
            .collect()
    }
}

fn unrecognized() -> io::Error {
    io::Error::other("Формат плана пакетного менеджера не распознан. Очистка остановлена.")
}

fn text(output: &Output) -> io::Result<std::borrow::Cow<'_, str>> {
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "Пакетный менеджер вернул ошибку: {}",
            details.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout))
}

fn checked_names<'a>(lines: impl Iterator<Item = &'a str>) -> io::Result<BTreeSet<String>> {
    lines
        .filter(|name| !name.is_empty())
        .map(|name| {
            if valid_package(name) {
                Ok(name.to_owned())
            } else {
                Err(unrecognized())
            }
        })
        .collect()
}

fn dnf_plan(output: Output) -> io::Result<BTreeSet<String>> {
    let error = String::from_utf8_lossy(&output.stderr);
    let listing = String::from_utf8_lossy(&output.stdout);
    if output.status.code() != Some(1) || !error.contains("Operation aborted by the user.") {
        return Err(io::Error::other(format!(
            "DNF5 не подтвердил план удаления: {}",
            error.trim()
        )));
    }
    let (_, body) = listing
        .split_once("\nRemoving:\n")
        .ok_or_else(unrecognized)?;
    let (rows, summary) = body
        .split_once("Transaction Summary:")
        .ok_or_else(unrecognized)?;
    let summary: Vec<_> = summary.split_whitespace().collect();
    let ["Removing:", count, "package" | "packages"] = summary.as_slice() else {
        return Err(unrecognized());
    };
    let count = count.parse::<usize>().map_err(|_| unrecognized())?;
    let mut names = BTreeSet::new();
    for line in rows.lines().filter(|line| !line.trim().is_empty()) {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [name, arch, version, _, ..] = fields.as_slice() else {
            return Err(unrecognized());
        };
        let id = format!("{name}-{version}.{arch}");
        if !valid_package(&id) || !names.insert(id) {
            return Err(unrecognized());
        }
    }
    if names.len() != count || count == 0 {
        return Err(unrecognized());
    }
    Ok(names)
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let value = tag
        .strip_prefix(&key)
        .or_else(|| tag.split_once(&format!(" {key}")).map(|(_, value)| value))?;
    Some(value.split_once('"')?.0)
}

fn zypper_plan(listing: &str) -> io::Result<BTreeSet<String>> {
    let (_, summary) = listing
        .split_once("<install-summary ")
        .ok_or_else(unrecognized)?;
    let (header, body) = summary.split_once('>').ok_or_else(unrecognized)?;
    let count = attr(header, "packages-to-change")
        .and_then(|value| value.parse::<usize>().ok())
        .ok_or_else(unrecognized)?;
    let body = body
        .split_once("</install-summary>")
        .ok_or_else(unrecognized)?
        .0
        .trim();
    if count == 0 && body.is_empty() {
        return Ok(BTreeSet::new());
    }
    let only_removals = body
        .strip_prefix("<to-remove>")
        .and_then(|body| body.strip_suffix("</to-remove>"))
        .ok_or_else(unrecognized)?;
    let mut names = BTreeSet::new();
    for entry in only_removals.split("<solvable ").skip(1) {
        let tag = entry.split_once('>').ok_or_else(unrecognized)?.0;
        if attr(tag, "type") != Some("package") {
            return Err(unrecognized());
        }
        let name = attr(tag, "name").ok_or_else(unrecognized)?;
        let arch = attr(tag, "arch").ok_or_else(unrecognized)?;
        let edition = attr(tag, "edition").ok_or_else(unrecognized)?;
        let id = format!("{name}.{arch}={edition}");
        if !valid_package(&id) || !names.insert(id) {
            return Err(unrecognized());
        }
    }
    if names.len() != count || count == 0 {
        return Err(unrecognized());
    }
    Ok(names)
}

fn apk_plan(listing: &str) -> io::Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    let mut total = None;
    for line in listing.lines().filter(|line| line.starts_with('(')) {
        let (sequence, step) = line.split_once(") ").ok_or_else(unrecognized)?;
        let (index, count) = sequence[1..].split_once('/').ok_or_else(unrecognized)?;
        let index = index.parse::<usize>().map_err(|_| unrecognized())?;
        let count = count.parse::<usize>().map_err(|_| unrecognized())?;
        let name = step
            .strip_prefix("Purging ")
            .and_then(|step| step.split_whitespace().next())
            .ok_or_else(unrecognized)?;
        if !valid_package(name)
            || index != names.len() + 1
            || total.is_some_and(|expected| expected != count)
            || !names.insert(name.to_owned())
        {
            return Err(unrecognized());
        }
        total = Some(count);
    }
    if total.is_some_and(|count| count != names.len())
        || !listing.lines().any(|line| line.starts_with("OK:"))
    {
        return Err(unrecognized());
    }
    Ok(names)
}
