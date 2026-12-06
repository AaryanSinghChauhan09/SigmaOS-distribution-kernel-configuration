// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-distribution-kernel-configuration: distribution kernel configuration component model.
//!
//! Real implementation: configurations, events, validation, deterministic storage.
//! Replaces the placeholder stub.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Configuration {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub subject: String,
    pub detail: String,
    pub timestamp: u64,
}

#[derive(Debug)]
pub enum DistributionKernelConfigurationError {
    EmptyConfigurationName,
    DuplicateConfiguration(String),
    EmptyEventSubject,
    /// Filesystem failure during store persistence.
    Io(std::io::Error),
    /// A malformed line in the store file (1-based line number).
    CorruptLine(usize),
}

impl fmt::Display for DistributionKernelConfigurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyConfigurationName => write!(f, "configuration name must not be empty"),
            Self::DuplicateConfiguration(id) => write!(f, "duplicate configuration {:?}", id),
            Self::EmptyEventSubject => write!(f, "event subject must not be empty"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::CorruptLine(n) => write!(f, "corrupt store line {n}"),
        }
    }
}

impl std::error::Error for DistributionKernelConfigurationError {}

pub struct DistributionKernelConfiguration {
    pub name: String,
    configurations: BTreeMap<String, Configuration>,
    events: BTreeMap<String, Event>,
}

impl DistributionKernelConfiguration {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            configurations: BTreeMap::new(),
            events: BTreeMap::new(),
        }
    }

    pub fn add_configuration(
        &mut self,
        item: Configuration,
    ) -> Result<(), DistributionKernelConfigurationError> {
        if item.name.trim().is_empty() {
            return Err(DistributionKernelConfigurationError::EmptyConfigurationName);
        }
        let id = item.id.clone();
        if self.configurations.contains_key(&id) {
            return Err(DistributionKernelConfigurationError::DuplicateConfiguration(id.clone()));
        }
        self.configurations.insert(id, item);
        Ok(())
    }

    pub fn configuration_count(&self) -> usize {
        self.configurations.len()
    }

    pub fn get_configuration(&self, id: &str) -> Option<&Configuration> {
        self.configurations.get(id)
    }

    pub fn add_event(&mut self, event: Event) -> Result<(), DistributionKernelConfigurationError> {
        if event.subject.trim().is_empty() {
            return Err(DistributionKernelConfigurationError::EmptyEventSubject);
        }
        self.events.insert(event.id.clone(), event);
        Ok(())
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn get_event(&self, id: &str) -> Option<&Event> {
        self.events.get(id)
    }

    /// Iterate over stored configurations in id order.
    pub fn configurations(&self) -> impl Iterator<Item = &Configuration> {
        self.configurations.values()
    }

    /// Iterate over recorded events in id order.
    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.events.values()
    }

    /// Persist configurations and events to `path` in a tab-separated text
    /// format. Field tabs/newlines are flattened to spaces on write.
    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        let flat = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let mut out = String::new();
        for m in self.configurations.values() {
            out.push_str(&format!(
                "M\t{}\t{}\t{}\t{}\n",
                flat(&m.id),
                flat(&m.name),
                flat(&m.kind),
                flat(&m.detail)
            ));
        }
        for e in self.events.values() {
            out.push_str(&format!(
                "E\t{}\t{}\t{}\t{}\n",
                flat(&e.id),
                flat(&e.subject),
                flat(&e.detail),
                e.timestamp
            ));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, out)
    }

    /// Load configurations and events previously written by
    /// [`DistributionKernelConfiguration::save_to`]. A missing file yields an empty store;
    /// malformed lines are rejected.
    pub fn load_from(path: &std::path::Path) -> Result<Self, DistributionKernelConfigurationError> {
        let mut store = Self::new("default");
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(store),
            Err(e) => return Err(DistributionKernelConfigurationError::Io(e)),
        };
        for (lineno, line) in text.lines().enumerate() {
            let bad = || DistributionKernelConfigurationError::CorruptLine(lineno + 1);
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["M", id, name, kind, detail] => {
                    store
                        .add_configuration(Configuration {
                            id: (*id).into(),
                            name: (*name).into(),
                            kind: (*kind).into(),
                            detail: (*detail).into(),
                        })
                        .map_err(|_| bad())?;
                }
                ["E", id, subject, detail, ts] => {
                    let timestamp = ts.parse::<u64>().map_err(|_| bad())?;
                    store
                        .add_event(Event {
                            id: (*id).into(),
                            subject: (*subject).into(),
                            detail: (*detail).into(),
                            timestamp,
                        })
                        .map_err(|_| bad())?;
                }
                _ => return Err(bad()),
            }
        }
        Ok(store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_configuration(id: &str, name: &str) -> Configuration {
        Configuration {
            id: id.into(),
            name: name.into(),
            kind: "default".into(),
            detail: String::new(),
        }
    }

    #[test]
    fn test_create() {
        let m = DistributionKernelConfiguration::new("DistributionKernelConfiguration");
        assert_eq!(m.name, "DistributionKernelConfiguration");
        assert_eq!(m.configuration_count(), 0);
        assert_eq!(m.event_count(), 0);
    }

    #[test]
    fn test_add_configuration() {
        let mut m = DistributionKernelConfiguration::new("DistributionKernelConfiguration");
        m.add_configuration(sample_configuration("a1", "Alpha"))
            .unwrap();
        assert_eq!(m.configuration_count(), 1);
        assert!(m.get_configuration("a1").is_some());
    }

    #[test]
    fn test_empty_name_rejected() {
        let mut m = DistributionKernelConfiguration::new("DistributionKernelConfiguration");
        assert!(m
            .add_configuration(sample_configuration("x", "   "))
            .is_err());
    }

    #[test]
    fn test_duplicate_rejected() {
        let mut m = DistributionKernelConfiguration::new("DistributionKernelConfiguration");
        m.add_configuration(sample_configuration("x", "One"))
            .unwrap();
        assert!(m
            .add_configuration(sample_configuration("x", "Two"))
            .is_err());
    }

    #[test]
    fn test_event_validation() {
        let mut m = DistributionKernelConfiguration::new("DistributionKernelConfiguration");
        let bad = Event {
            id: "e1".into(),
            subject: "".into(),
            detail: String::new(),
            timestamp: 0,
        };
        assert!(m.add_event(bad).is_err());
        let good = Event {
            id: "e1".into(),
            subject: "boot".into(),
            detail: String::new(),
            timestamp: 1,
        };
        m.add_event(good).unwrap();
        assert_eq!(m.event_count(), 1);
    }
}
