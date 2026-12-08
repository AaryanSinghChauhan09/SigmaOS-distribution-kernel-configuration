#![forbid(unsafe_code)]
//! SigmaOS-distribution-kernel-configuration — kernel .config audit.
//!
//! Parses /boot/config-* files (CONFIG_X=y/m/not set), diffs
//! against a recommended profile, and detects missing required
//! options for SigmaOS (overlayfs, btrfs, cgroups, namespaces).

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigValue {
    Yes,
    Module,
    No,
    String(String),
    Number(i64),
}

#[derive(Debug, Clone)]
pub struct KernelConfig {
    pub path: String,
    pub values: BTreeMap<String, ConfigValue>,
}

/// Parse a kernel .config file.
pub fn parse_config(text: &str, path: &str) -> KernelConfig {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        let l = line.trim();
        if !l.starts_with("CONFIG_") {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let key = k.to_string();
            let val = match v.trim().trim_matches('"') {
                "y" => ConfigValue::Yes,
                "m" => ConfigValue::Module,
                "n" => ConfigValue::No,
                s if s.parse::<i64>().is_ok() => ConfigValue::Number(s.parse().unwrap()),
                s => ConfigValue::String(s.to_string()),
            };
            values.insert(key, val);
        }
    }
    KernelConfig {
        path: path.to_string(),
        values,
    }
}

/// Is CONFIG_X set (y or m)?
pub fn is_set(c: &KernelConfig, key: &str) -> bool {
    matches!(
        c.values.get(key),
        Some(ConfigValue::Yes | ConfigValue::Module)
    )
}

/// Is CONFIG_X = y specifically (not module)?
pub fn is_builtin(c: &KernelConfig, key: &str) -> bool {
    matches!(c.values.get(key), Some(ConfigValue::Yes))
}

/// Get string/number value.
pub fn get_str<'a>(c: &'a KernelConfig, key: &str) -> Option<&'a str> {
    match c.values.get(key) {
        Some(ConfigValue::String(s)) => Some(s.as_str()),
        Some(ConfigValue::Number(n)) => Some(Box::leak(n.to_string().into_boxed_str())),
        _ => None,
    }
}

/// Required options for SigmaOS base (name → min level: "y" or "m" ok).
pub const REQUIRED: &[(&str, &str)] = &[
    ("CONFIG_OVERLAY_FS", "filesystem overlay for containers"),
    ("CONFIG_BTRFS_FS", "btrfs support"),
    ("CONFIG_EXT4_FS", "ext4 support"),
    ("CONFIG_CGROUPS", "cgroup hierarchy"),
    ("CONFIG_CGROUP_BPF", "cgroup-bpf for systemd"),
    ("CONFIG_NAMESPACES", "mount/pid/net namespaces"),
    ("CONFIG_USER_NS", "unprivileged userns (rootless podman)"),
    ("CONFIG_MEMCG", "memory cgroup for systemd-oomd"),
    ("CONFIG_CPUSETS", "cpuset cgroup"),
    ("CONFIG_BLK_CGROUP", "blkio cgroup"),
    ("CONFIG_SECCOMP", "seccomp-bpf sandboxing"),
    ("CONFIG_SECCOMP_FILTER", "seccomp filters"),
    ("CONFIG_KEYS", "kernel keyring"),
    ("CONFIG_TMPFS", "tmpfs /tmp /run"),
    ("CONFIG_DEVTMPFS", "devtmpfs for /dev"),
    ("CONFIG_VIRTIO", "virtio for VMs"),
    ("CONFIG_VIRTIO_PCI", "virtio pci transport"),
    ("CONFIG_EXT4_FS_SECURITY", "ext4 LSM xattrs"),
    ("CONFIG_SECURITY_SELINUX", "SELinux (or AppArmor alt)"),
    ("CONFIG_AUDIT", "audit subsystem"),
    ("CONFIG_FANOTIFY", "fanotify for AV"),
    ("CONFIG_INOTIFY_USER", "inotify for file managers"),
    ("CONFIG_FUSE_FS", "FUSE for user mounts"),
    ("CONFIG_OVERLAY_FS", "overlayfs (dup ok)"),
];

/// Audit a config: missing required options.
pub fn audit(c: &KernelConfig) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (key, why) in REQUIRED {
        if !seen.insert(*key) {
            continue;
        }
        if !is_set(c, key) {
            out.push((key.to_string(), format!("missing: {why}")));
        }
    }
    out
}

/// Diff two configs: options that differ.
pub fn diff(a: &KernelConfig, b: &KernelConfig) -> Vec<(String, ConfigValue, ConfigValue)> {
    let mut out = Vec::new();
    for (k, va) in &a.values {
        if let Some(vb) = b.values.get(k) {
            if va != vb {
                out.push((k.clone(), va.clone(), vb.clone()));
            }
        }
    }
    out
}

/// Find config files in a dir (config-* or config).
pub fn find_configs(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n == "config" || (n.starts_with("config-") && !n.contains('.')) {
            out.push(e.path());
        }
    }
    out.sort();
    out
}

/// Extract kernel version from filename "config-6.1.0-xyz".
pub fn version_from_name(name: &str) -> Option<String> {
    name.strip_prefix("config-").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_config_values() {
        let t = "CONFIG_OVERLAY_FS=y\nCONFIG_BTRFS_FS=m\nCONFIG_FOO=\"bar\"\nCONFIG_NUM=42\n# comment\n";
        let c = parse_config(t, "test");
        assert!(is_builtin(&c, "CONFIG_OVERLAY_FS"));
        assert!(is_set(&c, "CONFIG_BTRFS_FS")); // module counts
        assert!(!is_builtin(&c, "CONFIG_BTRFS_FS"));
        assert_eq!(get_str(&c, "CONFIG_FOO"), Some("bar"));
    }

    #[test]
    fn audit_missing() {
        let c = parse_config("CONFIG_OVERLAY_FS=y\n", "t");
        let missing = audit(&c);
        assert!(missing.len() > 20); // most required missing
        assert!(missing.iter().any(|(k, _)| k == "CONFIG_CGROUPS"));
    }

    #[test]
    fn diff_configs() {
        let a = parse_config("CONFIG_X=y\nCONFIG_Y=m\n", "a");
        let b = parse_config("CONFIG_X=m\nCONFIG_Y=m\n", "b");
        let d = diff(&a, &b);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].0, "CONFIG_X");
    }

    #[test]
    fn version_extract() {
        assert_eq!(
            version_from_name("config-6.1.0-14-generic").unwrap(),
            "6.1.0-14-generic"
        );
        assert!(version_from_name("config").is_none());
    }
}
