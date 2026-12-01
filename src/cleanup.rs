mod backend;

use super::system_tool;
use backend::{Backend, Manager};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::{Command, Output};

const REMOVE_OPTIONS: &[&str] = &[
    "-o",
    "APT::Get::AutomaticRemove=false",
    "-o",
    "APT::Get::Purge=false",
    "-o",
    "APT::Get::Assume-Yes=false",
];

#[derive(Clone, Copy)]
enum Kind {
    Kernel,
    Dependency,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Kernel => "Старое ядро",
            Self::Dependency => "Лишняя зависимость",
        }
    }
}

fn valid_package(name: &str) -> bool {
    name.strip_prefix('.')
        .unwrap_or(name)
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"+.-_:=".contains(&ch))
        && name.bytes().filter(|ch| *ch == b':').count() <= 1
        && name.bytes().filter(|ch| *ch == b'=').count() <= 1
}
fn removals(output: Output) -> io::Result<BTreeSet<String>> {
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "APT не смог подготовить план: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let mut packages = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if line.starts_with("Inst ") || line.starts_with("Purg ") || line.starts_with("Conf ") {
            return Err(io::Error::other(
                "План APT включает действия помимо удаления пакетов.",
            ));
        }
        if let Some(line) = line.strip_prefix("Remv ") {
            let name = line.split_whitespace().next().unwrap_or_default();
            if !valid_package(name) {
                return Err(io::Error::other(
                    "APT вернул неизвестный формат имени пакета.",
                ));
            }
            packages.insert(name.to_owned());
        }
    }
    Ok(packages)
}

fn older_than(version: &str, other: &str) -> bool {
    system_tool("dpkg").is_some_and(|dpkg| {
        Command::new(dpkg)
            .args(["--compare-versions", version, "lt", other])
            .status()
            .is_ok_and(|status| status.success())
    })
}

fn flavor(release: &str) -> Option<&str> {
    let (_, suffix) = release.split_once('-')?;
    let flavor = suffix.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '-');
    (!flavor.is_empty()).then_some(flavor)
}

fn old_boot_releases() -> Option<Vec<String>> {
    let running = fs::read_to_string("/proc/sys/kernel/osrelease").ok()?;
    removable_boot_releases(running.trim(), Path::new("/boot"), older_than)
}

fn removable_boot_releases(
    running: &str,
    boot: &Path,
    is_older: impl Fn(&str, &str) -> bool,
) -> Option<Vec<String>> {
    let current_flavor = flavor(running)?;
    let has_boot_files = |release: &str| {
        boot.join(format!("vmlinuz-{release}")).is_file()
            && boot.join(format!("initrd.img-{release}")).is_file()
    };
    if !has_boot_files(running) {
        return None;
    }
    let mut older: Vec<String> = fs::read_dir(boot)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| name.strip_prefix("vmlinuz-").map(str::to_owned))
        .filter(|release| {
            flavor(release) == Some(current_flavor)
                && has_boot_files(release)
                && is_older(release, running)
        })
        .collect();
    // Keep the newest older image as a rollback option, regardless of APT's policy.
    if let Some(backup) = older
        .iter()
        .cloned()
        .reduce(|a, b| if is_older(&a, &b) { b } else { a })
    {
        older.retain(|release| release != &backup);
    }
    Some(older)
}

fn classify(name: &str, old: &[String]) -> Option<Kind> {
    let package = name.split(':').next().unwrap_or_default();
    if package == "linux"
        || package == "kernel"
        || package.starts_with("linux-")
        || package.starts_with("kernel-")
    {
        return old
            .iter()
            .any(|release| {
                [
                    "linux-image-",
                    "linux-image-unsigned-",
                    "linux-modules-",
                    "linux-modules-extra-",
                    "linux-headers-",
                ]
                .iter()
                .any(|prefix| package.strip_prefix(prefix) == Some(release.as_str()))
            })
            .then_some(Kind::Kernel);
    }
    if [
        "grub",
        "shim",
        "systemd",
        "initramfs-tools",
        "dracut",
        "cryptsetup",
        "efibootmgr",
        "apt",
        "dnf",
        "dnf5",
        "zypper",
        "pacman",
        "apk-tools",
        "rpm",
        "sudo",
        "doas",
    ]
    .iter()
    .any(|prefix| {
        package == *prefix
            || package
                .strip_prefix(prefix)
                .is_some_and(|suffix| suffix.starts_with('-'))
    }) {
        return None;
    }
    Some(Kind::Dependency)
}

fn rpm_older(version: &str, other: &str) -> bool {
    system_tool("rpm").is_some_and(|rpm| {
        Command::new(rpm)
            .env("SYSTEMCARE_VERSION", version)
            .env("SYSTEMCARE_OTHER_VERSION", other)
            .args(["--eval", "%{lua:print(rpm.vercmp(os.getenv('SYSTEMCARE_VERSION'), os.getenv('SYSTEMCARE_OTHER_VERSION')))}"])
            .output().is_ok_and(|output| output.status.success() && output.stdout.starts_with(b"-1"))
    })
}

fn dnf_kernel_candidates(backend: &Backend) -> io::Result<Option<Vec<String>>> {
    let running = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    let running = running.trim();
    let bootable = |release: &str| {
        Path::new("/boot")
            .join(format!("vmlinuz-{release}"))
            .is_file()
            && Path::new("/boot")
                .join(format!("initramfs-{release}.img"))
                .is_file()
    };
    if !bootable(running) {
        return Ok(None);
    }
    let installed = backend.dnf_query("--installonly", false)?;
    let cores: Vec<_> = installed
        .iter()
        .filter(|(_, name, _)| name == "kernel-core")
        .collect();
    if !cores.iter().any(|entry| entry.2 == running) {
        return Ok(None);
    }
    let backup = cores
        .iter()
        .map(|entry| entry.2.as_str())
        .filter(|release| bootable(release) && rpm_older(release, running))
        .reduce(|a, b| if rpm_older(a, b) { b } else { a });
    let Some(backup) = backup else {
        return Ok(Some(Vec::new()));
    };
    let old: BTreeSet<_> = cores
        .iter()
        .map(|entry| entry.2.as_str())
        .filter(|release| bootable(release) && rpm_older(release, backup))
        .collect();
    let candidates = backend
        .dnf_query("--installonly", true)?
        .into_iter()
        .filter(|(_, name, release)| name.starts_with("kernel") && old.contains(release.as_str()))
        .map(|(id, _, _)| id)
        .collect();
    Ok(Some(candidates))
}

fn elevated() -> io::Result<bool> {
    let credentials = fs::read_to_string("/proc/self/status")?;
    Ok(credentials
        .lines()
        .find_map(|line| line.strip_prefix("Uid:")?.split_whitespace().nth(1))
        == Some("0"))
}

fn zypper_kernel_candidates(backend: &Backend) -> io::Result<Option<BTreeSet<String>>> {
    let release = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    let running = release.trim();
    let boot = Path::new("/boot");
    let bootable = |release: &str| {
        boot.join(format!("vmlinuz-{release}")).is_file()
            && boot.join(format!("initrd-{release}")).is_file()
    };
    if !bootable(running) {
        return Ok(None);
    }
    if elevated()? {
        return backend.zypper_kernels();
    }

    // The native Zypper simulation needs root. Offer a conservative preview
    // from RPM ownership here, then require the native plan after elevation.
    let Some((_, flavor)) = running.rsplit_once('-') else {
        return Ok(None);
    };
    let Some(rpm) = system_tool("rpm") else {
        return Ok(None);
    };
    let owner = |release: &str| -> Option<String> {
        let output = Command::new(&rpm)
            .args(["-qf", "--qf", "%{NAME}.%{ARCH}=%{EVR}\n"])
            .arg(boot.join(format!("vmlinuz-{release}")))
            .output()
            .ok()?;
        let id = String::from_utf8(output.stdout).ok()?;
        let id = id.trim();
        (output.status.success() && id.starts_with("kernel-") && valid_package(id))
            .then(|| id.to_owned())
    };
    if owner(running).is_none() {
        return Ok(None);
    }
    let older: Vec<_> = fs::read_dir(boot)?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| name.strip_prefix("vmlinuz-").map(str::to_owned))
        .filter(|release| {
            release
                .rsplit_once('-')
                .is_some_and(|(_, variant)| variant == flavor)
                && bootable(release)
                && rpm_older(release, running)
        })
        .filter_map(|release| owner(&release).map(|id| (release, id)))
        .collect();
    let backup = older
        .iter()
        .map(|(release, _)| release.as_str())
        .reduce(|a, b| if rpm_older(a, b) { b } else { a });
    Ok(Some(
        older
            .iter()
            .filter(|(release, _)| backup.is_some_and(|backup| rpm_older(release, backup)))
            .map(|(_, id)| id.clone())
            .collect(),
    ))
}
fn candidates(backend: &Backend) -> io::Result<(BTreeMap<String, Kind>, &'static str)> {
    let old = if backend.manager == Manager::Apt {
        old_boot_releases()
    } else {
        None
    };
    let found = backend.unused()?;
    let mut packages: BTreeMap<_, _> = found
        .into_iter()
        .filter_map(|(id, name)| {
            let kind = classify(&name, old.as_deref().unwrap_or_default())?;
            Some((id, kind))
        })
        .collect();

    let kernel_status = match backend.manager {
        Manager::Apt if old.is_some() => "",
        Manager::Dnf => match dnf_kernel_candidates(backend)? {
            Some(kernels) => {
                packages.extend(kernels.into_iter().map(|id| (id, Kind::Kernel)));
                ""
            }
            None => "Ядра защищены: загруженная версия не сопоставлена с установленным ядром и файлами в /boot.",
        },
        Manager::Zypper => match zypper_kernel_candidates(backend)? {
            Some(kernels) => {
                packages.extend(kernels.into_iter().map(|id| (id, Kind::Kernel)));
                ""
            }
            None => "Ядра защищены: нужны файлы загруженного ядра в /boot и политика Zypper с резервными версиями.",
        },
        Manager::Apt => "Ядра защищены: загруженная версия не сопоставлена с файлами в /boot.",
        _ => "В этом режиме ядра защищены. Показаны только ненужные зависимости.",
    };
    Ok((packages, kernel_status))
}
fn validated_selection(
    packages: &[&str],
) -> io::Result<(Backend, BTreeSet<String>, BTreeMap<String, Kind>)> {
    if packages.is_empty() || packages.iter().any(|name| !valid_package(name)) {
        return Err(io::Error::other(
            "Выберите корректные имена пакетов из списка очистки.",
        ));
    }
    let approved: BTreeSet<String> = packages.iter().map(|name| (*name).to_owned()).collect();
    let backend = Backend::detect()?;
    let (available, _) = candidates(&backend)?;
    if approved.iter().any(|name| !available.contains_key(name)) {
        return Err(io::Error::other(
            "Список кандидатов изменился. Откройте очистку заново.",
        ));
    }
    Ok((backend, approved, available))
}

fn exact_plan(backend: &Backend, approved: &BTreeSet<String>) -> io::Result<()> {
    let planned = backend.plan(approved)?;
    if planned != *approved {
        return Err(io::Error::other(format!(
            "Выбранный набор затрагивает другие пакеты или изменился. План пакетного менеджера: {}",
            planned.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    Ok(())
}

fn preview(packages: &[&str], json: bool) -> io::Result<()> {
    let (backend, approved, available) = validated_selection(packages)?;
    exact_plan(&backend, &approved)?;
    let sizes = backend.installed_sizes();
    let total = approved
        .iter()
        .try_fold(0u64, |total, name| total.checked_add(*sizes.get(name)?));
    if json {
        return crate::write_json(&serde_json::json!({
            "schema_version": 1, "estimated_bytes": total,
            "packages": approved.iter().map(|name| serde_json::json!({
                "name": name, "reason": available[name].label(), "estimated_bytes": sizes.get(name)
            })).collect::<Vec<_>>()
        }));
    }
    for name in &approved {
        let size = sizes.get(name).map_or_else(
            || "размер неизвестен".into(),
            |bytes| format!("{:.2} МиБ", *bytes as f64 / 1048576.0),
        );
        println!("{name}  ·  {}  ·  {size}", available[name].label());
    }
    if let Some(bytes) = total {
        println!(
            "Освободится примерно {:.2} МиБ ({bytes} байт).",
            bytes as f64 / 1048576.0
        );
    } else {
        println!("Общий объём неизвестен: для части пакетов нет данных о размере.");
    }
    Ok(())
}

fn remove(packages: &[&str]) -> io::Result<()> {
    let (backend, approved, _) = validated_selection(packages)?;
    if !elevated()? {
        let elevation = system_tool("sudo").or_else(|| system_tool("doas")).ok_or_else(|| {
            io::Error::other("Для удаления нужны права администратора. Запустите systemcare cleanup из административного терминала.")
        })?;
        let status = Command::new(elevation)
            .arg("--")
            .arg(std::env::current_exe()?)
            .args(["cleanup", "--remove"])
            .args(&approved)
            .status()?;
        return if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(
                "Очистка с правами администратора не завершилась.",
            ))
        };
    }

    exact_plan(&backend, &approved)?;

    println!(
        "К удалению: {}",
        approved.iter().cloned().collect::<Vec<_>>().join(", ")
    );
    print!("Удалить эти пакеты? Введите «да» или «yes»: ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if !matches!(answer.trim(), "да" | "yes") {
        println!("Очистка отменена.");
        return Ok(());
    }
    if backend.plan(&approved)? != approved {
        return Err(io::Error::other(
            "План изменился после подтверждения. Очистка отменена.",
        ));
    }
    if !backend.removal(&approved, false).status()?.success() {
        return Err(io::Error::other(
            "Пакетный менеджер отменил удаление или вернул ошибку.",
        ));
    }
    Ok(())
}

pub fn run(args: &[&str]) -> io::Result<()> {
    match args {
        ["--preview", "--json", names @ ..] => preview(names, true),
        ["--preview", names @ ..] => preview(names, false),
        ["--remove", names @ ..] => {
            if !io::stdin().is_terminal() {
                return Err(io::Error::other(
                    "Для подтверждения удаления запустите команду в интерактивном терминале.",
                ));
            }
            remove(names)
        }
        [] | ["--candidates"] => {
            let (packages, kernel_status) = candidates(&Backend::detect()?)?;
            if args == ["--candidates"] {
                for (name, kind) in packages {
                    println!("{}\t{name}", kind.label());
                }
                if !kernel_status.is_empty() {
                    eprintln!("{kernel_status}");
                }
                return Ok(());
            }
            if !kernel_status.is_empty() {
                println!("{kernel_status}");
            }
            if packages.is_empty() {
                println!("Кандидатов на очистку нет.");
                return Ok(());
            }
            let entries: Vec<_> = packages.into_iter().collect();
            for (index, (name, kind)) in entries.iter().enumerate() {
                println!("{:>3}. {}  [{}]", index + 1, name, kind.label());
            }
            if !io::stdin().is_terminal() {
                return Ok(());
            }
            print!("Введите номера через пробел. Пустая строка отменяет очистку: ");
            io::stdout().flush()?;
            let mut input = String::new();
            io::stdin().read_line(&mut input)?;
            let selected = input
                .split_whitespace()
                .map(|number| {
                    number
                        .parse::<usize>()
                        .ok()
                        .and_then(|number| number.checked_sub(1))
                        .and_then(|index| entries.get(index))
                        .map(|(name, _)| name.as_str())
                        .ok_or_else(|| io::Error::other("В списке нет введённого номера."))
                })
                .collect::<io::Result<Vec<_>>>()?;
            if selected.is_empty() {
                return Ok(());
            }
            remove(&selected)
        }
        _ => Err(io::Error::other(
            "Используйте systemcare cleanup или systemcare cleanup --candidates.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_running_backup_newer_and_other_flavors() {
        let boot =
            std::env::temp_dir().join(format!("systemcare-boot-test-{}", std::process::id()));
        fs::create_dir(&boot).unwrap();
        let releases = [
            "6.1.0-9-amd64",
            "6.1.0-10-amd64",
            "6.1.0-12-amd64",
            "6.1.0-13-amd64",
            "6.1.0-8-cloud-amd64",
        ];
        for release in releases {
            for stem in ["vmlinuz-", "initrd.img-"] {
                fs::write(boot.join(format!("{stem}{release}")), []).unwrap();
            }
        }
        let sequence = |release: &str| release.split('-').nth(1).unwrap().parse::<u32>().unwrap();
        let is_older = |a: &str, b: &str| sequence(a) < sequence(b);
        let removable = removable_boot_releases("6.1.0-12-amd64", &boot, is_older).unwrap();
        assert_eq!(removable, ["6.1.0-9-amd64"]);
        assert!(classify("linux-image-6.1.0-9-amd64", &removable).is_some());
        assert!(classify("linux-modules-6.1.0-10-amd64", &removable).is_none());
        assert!(classify("linux-image-6.1.0-12-amd64", &removable).is_none());
        assert!(classify("grub-efi-amd64", &removable).is_none());
        assert!(removable_boot_releases("6.1.0-14-amd64", &boot, is_older).is_none());
        for release in releases {
            for stem in ["vmlinuz-", "initrd.img-"] {
                fs::remove_file(boot.join(format!("{stem}{release}"))).unwrap();
            }
        }
        fs::remove_dir(boot).unwrap();
    }
}
