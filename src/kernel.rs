use super::{release_value, system_tool};
use crate::progress;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

fn kernel_package(name: &str) -> bool {
    matches!(
        name,
        "kernel"
            | "kernel-core"
            | "kernel-default"
            | "kernel-preempt"
            | "kernel-rt"
            | "kernel-rt-core"
            | "kernel-debug"
            | "kernel-debug-core"
            | "kernel-longterm"
            | "linux"
            | "linux-lts"
            | "linux-zen"
            | "linux-hardened"
            | "linux-virt"
            | "linux-rpi"
            | "linux-edge"
            | "linux-stable"
            | "linux-aws"
            | "linux-azure"
            | "linux-oem"
            | "linux-raspi"
    ) || [
        "linux-image-",
        "linux-generic",
        "linux-aws-",
        "linux-azure-",
        "linux-oem-",
        "linux-raspi-",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

fn has_index(directory: &str, matches: impl Fn(&str) -> bool) -> bool {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| matches(&entry.file_name().to_string_lossy()))
}

fn arch_kernel_packages(pacman: &Path) -> BTreeSet<String> {
    let markers: Vec<_> = fs::read_dir("/usr/lib/modules")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("pkgbase"))
        .filter(|path| path.is_file())
        .collect();
    if markers.is_empty() {
        return BTreeSet::new();
    }
    Command::new(pacman)
        .env("LC_ALL", "C")
        .args(["-Qoq", "--"])
        .args(markers)
        .output()
        .ok()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub fn check() -> io::Result<()> {
    progress::report(5, "Обновления ядра · подготовка");
    let running = fs::read_to_string("/proc/sys/kernel/osrelease")?;
    println!("Загруженное ядро: {}", running.trim());

    let unsupported = || io::Error::other("Для этой системы проверка пакетов ядра недоступна.");
    if Path::new("/run/ostree-booted").exists() {
        return Err(unsupported());
    }
    let (manager, _) = super::install_tool().ok_or_else(unsupported)?;
    let name = manager
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let (tool, args, refresh): (_, &[_], _) = match name {
        "apt-get" => ("apt", &["list", "--upgradable"], "apt-get update"),
        "dnf" => ("dnf", &["--cacheonly", "check-update"], "dnf makecache"),
        "zypper" => (
            "zypper",
            &["--non-interactive", "--no-refresh", "list-updates"],
            "zypper refresh",
        ),
        "pacman" => ("pacman", &["-Qu"], "синхронизация репозиториев Arch Linux"),
        "apk" => (
            "apk",
            &["--no-network", "list", "--upgradable"],
            "apk update",
        ),
        _ => return Err(unsupported()),
    };

    let indexed = match name {
        "apt-get" => has_index("/var/lib/apt/lists", |name| name.contains("_Packages")),
        "zypper" => has_index("/var/cache/zypp/solv", |name| !name.starts_with('@')),
        "pacman" => has_index("/var/lib/pacman/sync", |name| name.ends_with(".db")),
        "apk" => ["/etc/apk/cache", "/var/cache/apk"]
            .iter()
            .any(|dir| has_index(dir, |name| name.starts_with("APKINDEX."))),
        _ => true,
    };
    if !indexed {
        return Err(io::Error::other(format!(
            "Локальные индексы недоступны. Обновите их штатным способом ({refresh}) и повторите проверку."
        )));
    }

    let executable = system_tool(tool).ok_or_else(unsupported)?;
    let arch_kernels = if name == "pacman" {
        arch_kernel_packages(&executable)
    } else {
        BTreeSet::new()
    };
    progress::report(35, "Обновления ядра · чтение локальных индексов");
    let mut command = Command::new(executable);
    command.env("LC_ALL", "C").args(args);
    let output = command.output()?;
    progress::report(82, "Обновления ядра · анализ пакетов");
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    let listing = String::from_utf8_lossy(&output.stdout);
    let code = output.status.code();
    let success = output.status.success()
        || (name == "dnf" && code == Some(100))
        || (name == "pacman" && code == Some(1) && diagnostics.trim().is_empty());
    if !success
        || diagnostics.lines().any(|line| {
            let line = line.to_ascii_lowercase();
            line.contains("unable to open")
                || line.contains("database file")
                || line.contains("repository metadata expired")
                || line.contains("skipping")
        })
    {
        return Err(io::Error::other(format!(
            "Не удалось прочитать сведения об обновлениях. Проверьте кэш пакетного менеджера ({refresh}).\n{}{}",
            diagnostics.trim(), if diagnostics.trim().is_empty() { listing.trim() } else { "" }
        )));
    }

    let mut found = false;
    for line in listing.lines() {
        let first = line.split_whitespace().next().unwrap_or_default();
        let package = match name {
            "apt-get" => first.split('/').next().unwrap_or_default(),
            "dnf" => first.rsplit_once('.').map_or("", |(package, _)| package),
            "zypper" => line.split('|').nth(2).map_or("", str::trim),
            "apk" => line
                .split_once('{')
                .and_then(|(_, rest)| rest.split_once('}'))
                .map_or("", |(package, _)| package),
            _ => first,
        };
        if kernel_package(package) || arch_kernels.contains(package) {
            if !found {
                println!("Пакетный менеджер сообщает об обновлениях ядра:");
            }
            found = true;
            println!("  {}", line.trim());
        }
    }
    if !found {
        println!("В локальных индексах не найдено обновлений распознаваемых пакетов ядра.");
    }
    if !arch_kernels.is_empty() {
        println!(
            "Установленные пакеты ядер: {}.",
            arch_kernels.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    let distro = release_value("PRETTY_NAME").unwrap_or_else(|| "Linux".into());
    println!("Источник сведений об обновлениях: {tool}, локальные индексы {distro}.");
    progress::report(96, "Обновления ядра проверены");
    Ok(())
}
