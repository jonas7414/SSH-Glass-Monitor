// All three counts come from the same df -P -k row, in KiB. Reserved
// blocks can make Available smaller than Total - Used, even negative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    pub total: u64,
    pub used: u64,
    pub available: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disk {
    pub pct: u16,
    pub capacity: Option<Capacity>,
}

impl Disk {
    pub fn percent(pct: u16) -> Self {
        Self {
            pct,
            capacity: None,
        }
    }
}

pub fn parse(row: &str) -> Option<(&str, Disk)> {
    let (pct, fields) = row.split_once(' ')?;
    let mut disk = Disk::percent(pct.strip_suffix('%')?.parse().ok()?);
    // Keep percentage-only readings usable. Never reuse a previous capacity.
    let path = if fields.starts_with('/') {
        fields
    } else {
        let mut columns = fields.splitn(4, ' ');
        let total = columns.next()?.parse();
        let used = columns.next()?.parse();
        let available = columns.next()?.parse();
        if let (Ok(total), Ok(used), Ok(available)) = (total, used, available) {
            disk.capacity = Some(Capacity {
                total,
                used,
                available,
            });
        }
        columns.next()?
    };
    (path.starts_with('/') && path.len() <= 240 && !path.contains(char::is_control))
        .then_some((path, disk))
}

#[cfg(any(windows, test))]
pub fn size(kib: impl Into<i128>) -> String {
    let kib = kib.into();
    let mut scale = 1i128;
    let mut unit = "KiB";
    for next in ["MiB", "GiB", "TiB", "PiB", "EiB", "ZiB"] {
        if kib.abs() < scale * 1024 {
            break;
        }
        scale *= 1024;
        unit = next;
    }
    let value = format!("{:.2}", kib as f64 / scale as f64);
    format!(
        "{} {unit}",
        value.trim_end_matches('0').trim_end_matches('.')
    )
}

// Prefer a path boundary, falling back to whole characters for long names.
#[cfg(any(windows, test))]
pub fn wrap(mut path: &str, fits: impl Fn(&str) -> bool) -> Vec<&str> {
    let mut lines = Vec::new();
    while !path.is_empty() {
        let mut end = 0;
        for (offset, ch) in path.char_indices() {
            let next = offset + ch.len_utf8();
            if end > 0 && !fits(&path[..next]) {
                break;
            }
            end = next;
        }
        if end < path.len()
            && let Some(slash) = path[..end].rfind('/')
            && slash > end / 2
        {
            end = slash;
        }
        lines.push(&path[..end]);
        path = &path[end..];
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_every_character_even_in_a_long_filename() {
        let path = "/media/每日  資料/a-very-long-name-💾-with-spaces/";
        for width in 1..40 {
            let lines = wrap(path, |s| s.chars().count() <= width);
            assert_eq!(lines.concat(), path);
            assert!(
                lines
                    .iter()
                    .all(|s| (1..=width).contains(&s.chars().count()))
            );
        }
    }

    #[test]
    fn mount_and_reserved_space_survive_the_sample() {
        let (path, value) = parse("79% 100 75 20 /media/備份  pool/50% ").unwrap();
        assert_eq!(path, "/media/備份  pool/50% ");
        assert_eq!(value.pct, 79);
        assert_eq!(
            value.capacity,
            Some(Capacity {
                total: 100,
                used: 75,
                available: 20
            })
        );
        assert_eq!(
            parse("101% 100 96 -1 /")
                .unwrap()
                .1
                .capacity
                .unwrap()
                .available,
            -1
        );
    }

    #[test]
    fn missing_counts_do_not_invent_capacity() {
        for row in ["23% /data", "23% 100 23 - /data", "23% x y z /data"] {
            assert_eq!(parse(row), Some(("/data", Disk::percent(23))));
        }
        for row in [
            "1% 100 1 99",
            "1% 100 1 99 relative",
            "1% /bad\tpath",
            "x% /",
        ] {
            assert!(parse(row).is_none());
        }
    }

    #[test]
    fn binary_units_handle_zero_and_large_filesystems() {
        assert_eq!(size(0), "0 KiB");
        assert_eq!(size(1023), "1023 KiB");
        assert_eq!(size(-1536), "-1.5 MiB");
        assert_eq!(size(104857600), "100 GiB");
        assert_eq!(size(1_u64 << 30), "1 TiB");
        assert_eq!(size(1_u64 << 50), "1 EiB");
    }
}
