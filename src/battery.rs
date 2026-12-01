use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const SYSFS: &str = "/sys/class/power_supply";

#[derive(Clone, Copy)]
pub struct Capacity {
    pub full: Option<u64>,
    pub design: Option<u64>,
}

impl Capacity {
    fn pair(self) -> Option<(u64, u64)> {
        Some((self.full?, self.design.filter(|&size| size > 0)?))
    }

    fn has_data(self) -> bool {
        self.full.is_some() || self.design.is_some()
    }
}

pub struct Battery {
    pub name: String,
    pub energy: Capacity,
    pub charge: Capacity,
    path: PathBuf,
}

fn attribute(path: &Path, key: &'static str) -> Option<String> {
    let value = fs::read_to_string(path.join(key)).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn number(path: &Path, key: &'static str) -> Option<u64> {
    attribute(path, key)?.parse().ok()
}

impl Battery {
    pub fn attribute(&self, key: &'static str) -> Option<String> {
        attribute(&self.path, key)
    }

    pub fn number(&self, key: &'static str) -> Option<u64> {
        number(&self.path, key)
    }

    pub fn health_percent(&self) -> Option<u64> {
        let (full, design) = self.energy.pair().or_else(|| self.charge.pair())?;
        u64::try_from(u128::from(full) * 100 / u128::from(design)).ok()
    }
}

pub fn read(root: &Path) -> io::Result<Vec<Battery>> {
    let mut batteries = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if attribute(&path, "type").as_deref() != Some("Battery") {
            continue;
        }
        batteries.push(Battery {
            name: entry.file_name().to_string_lossy().into_owned(),
            energy: Capacity {
                full: number(&path, "energy_full"),
                design: number(&path, "energy_full_design"),
            },
            charge: Capacity {
                full: number(&path, "charge_full"),
                design: number(&path, "charge_full_design"),
            },
            path,
        });
    }
    Ok(batteries)
}

fn write_field(out: &mut impl Write, label: &str, value: Option<impl Display>) -> io::Result<()> {
    match value {
        Some(value) => writeln!(out, "  {label}: {value}"),
        None => writeln!(out, "  {label}: нет данных"),
    }
}

pub fn write_status(root: &Path, out: &mut impl Write) -> io::Result<bool> {
    let batteries = read(root)?;
    if batteries.is_empty() {
        writeln!(out, "Батарея не обнаружена в sysfs.")?;
        return Ok(false);
    }
    for battery in batteries {
        writeln!(out, "Батарея {}", battery.name)?;
        write_field(out, "Состояние", battery.attribute("status"))?;
        write_field(out, "Заряд, %", battery.number("capacity"))?;
        for (capacity, unit) in [(battery.energy, "мкВт·ч"), (battery.charge, "мкА·ч")] {
            if capacity.has_data() {
                write_field(
                    out,
                    &format!("Текущая полная ёмкость, {unit}"),
                    capacity.full,
                )?;
                write_field(out, &format!("Проектная ёмкость, {unit}"), capacity.design)?;
            }
        }
        if !battery.energy.has_data() && !battery.charge.has_data() {
            write_field(out, "Ёмкость", None::<u64>)?;
        }
        write_field(out, "Мощность, мкВт", battery.attribute("power_now"))?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str, fields: &[(&str, &str)]) -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = loop {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir()
                    .join(format!("systemcare-sysfs-{}-{id}", std::process::id()));
                match fs::DirBuilder::new().mode(0o700).create(&path) {
                    Ok(()) => break path,
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("cannot create battery test fixture: {error}"),
                }
            };
            let fixture = Self(root);
            let entry = fixture.0.join(name);
            fs::create_dir(&entry).unwrap();
            for (key, value) in fields {
                fs::write(entry.join(key), format!("{value}\n")).unwrap();
            }
            fixture
        }

        fn status(&self) -> (bool, String) {
            let mut out = Vec::new();
            let found = write_status(&self.0, &mut out).unwrap();
            (found, String::from_utf8(out).unwrap())
        }

        fn health_percent(&self) -> Option<u64> {
            read(&self.0).unwrap()[0].health_percent()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reports_charge_capacity_in_microamp_hours() {
        let sysfs = Fixture::new(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Full"),
                ("capacity", "100"),
                ("charge_full", "3376000"),
                ("charge_full_design", "3376000"),
            ],
        );
        let (found, out) = sysfs.status();
        assert!(found);
        assert!(out.contains("Батарея BAT0\n  Состояние: Full\n  Заряд, %: 100\n"));
        assert!(out.contains("Текущая полная ёмкость, мкА·ч: 3376000\n"));
        assert!(out.contains("Проектная ёмкость, мкА·ч: 3376000\n"));
        assert!(!out.contains("мкВт·ч"));
        assert_eq!(sysfs.health_percent(), Some(100));
    }

    #[test]
    fn preserves_energy_capacity_and_power_units() {
        let sysfs = Fixture::new(
            "BAT1",
            &[
                ("type", "Battery"),
                ("energy_full", "36000000"),
                ("energy_full_design", "48000000"),
                ("power_now", "4200000"),
            ],
        );
        let (found, out) = sysfs.status();
        assert!(found);
        assert!(out.contains("Текущая полная ёмкость, мкВт·ч: 36000000\n"));
        assert!(out.contains("Проектная ёмкость, мкВт·ч: 48000000\n"));
        assert!(out.contains("Мощность, мкВт: 4200000\n"));
        assert!(!out.contains("мкА·ч"));
        assert_eq!(sysfs.health_percent(), Some(75));
    }

    #[test]
    fn does_not_mix_incomplete_capacity_pairs() {
        let sysfs = Fixture::new(
            "BAT0",
            &[
                ("type", "Battery"),
                ("energy_full", "36000000"),
                ("charge_full_design", "4000000"),
            ],
        );
        let (_, out) = sysfs.status();
        assert!(out.contains("Проектная ёмкость, мкВт·ч: нет данных\n"));
        assert!(out.contains("Текущая полная ёмкость, мкА·ч: нет данных\n"));
        assert_eq!(sysfs.health_percent(), None);
    }

    #[test]
    fn uses_charge_health_when_energy_design_is_unusable() {
        let sysfs = Fixture::new(
            "BAT0",
            &[
                ("type", "Battery"),
                ("energy_full", "36000000"),
                ("energy_full_design", "0"),
                ("charge_full", "3600000"),
                ("charge_full_design", "4000000"),
            ],
        );
        assert_eq!(sysfs.health_percent(), Some(90));
    }

    #[test]
    fn mains_entry_does_not_count_as_a_battery() {
        let sysfs = Fixture::new("AC", &[("type", "Mains"), ("online", "1")]);
        assert!(read(&sysfs.0).unwrap().is_empty());
        assert_eq!(
            sysfs.status(),
            (false, "Батарея не обнаружена в sysfs.\n".into())
        );
    }
}
