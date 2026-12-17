//! What install, remove and verify do and in which order. Everything Windows
//! does is behind [`System`], so the tests can stop at every step.

use std::collections::BTreeMap;

use crate::journal::{Entry, Step};

pub type Res<T> = Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    Root,
    TrustedPublisher,
    My,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertEntry {
    pub store: Store,
    pub thumbprint: String,
    pub has_key: bool,
}

pub trait System {
    fn root_exists(&self) -> Res<bool>;
    /// Create the helper's folder if needed and lock it to administrators.
    fn prepare_root(&mut self) -> Res<()>;
    fn prepare_work(&mut self) -> Res<()>;
    /// Create key, certificate and signed catalog. The key is gone on return.
    fn make_signed_catalog(&mut self) -> Res<String>;
    fn add_trust(&mut self) -> Res<()>;
    fn add_package(&mut self) -> Res<()>;
    fn remove_work(&mut self) -> Res<()>;
    fn remove_root(&mut self) -> Res<()>;
    fn note(&mut self, entry: Entry) -> Res<()>;
    fn entries(&self) -> Res<Option<Vec<Entry>>>;
    /// Every published `oemNN.inf` with its hash.
    fn inf_snapshot(&self) -> Res<BTreeMap<String, String>>;
    /// The names in a snapshot whose hash is this package's. Same original name
    /// with another hash is someone else's.
    fn ours(&self, snapshot: &BTreeMap<String, String>) -> Vec<String>;
    /// Certificates with exactly this package's subject.
    fn certs(&self) -> Res<Vec<CertEntry>>;
    fn device_present_on(&self, published: &str) -> Res<bool>;
    fn remove_absent_nodes(&mut self, published: &str) -> Res<()>;
    fn remove_package(&mut self, published: &str) -> Res<()>;
    fn remove_certs(&mut self) -> Res<()>;
    fn restore_running(&self) -> Res<bool>;
}

/// A published package other than ours that is gone or changed.
fn damaged(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>, ours: &[String]) -> Vec<String> {
    before
        .iter()
        .filter(|(name, hash)| !ours.contains(name) && after.get(*name) != Some(*hash))
        .map(|(name, _)| name.clone())
        .collect()
}

/// What stops the package from being ready for a restore. Empty means ready.
pub fn problems(packages: &[String], certs: &[CertEntry], entries: Option<&[Entry]>) -> Vec<&'static str> {
    let mut found = Vec::new();
    if packages.len() != 1 {
        found.push("Driverpakken er ikke lagt til nøyaktig én gang.");
    }
    let thumbprint_in = |store: Store| {
        let mut matches = certs.iter().filter(move |cert| cert.store == store);
        match (matches.next(), matches.next()) {
            (Some(cert), None) => Some(cert.thumbprint.as_str()),
            _ => None,
        }
    };
    let trusted = thumbprint_in(Store::Root);
    if trusted.is_none() || trusted != thumbprint_in(Store::TrustedPublisher) {
        found.push("Sertifikatet ligger ikke riktig i Windows sine tillitslagre.");
    }
    if certs.iter().any(|cert| cert.has_key) {
        found.push("En privat nøkkel finnes fortsatt.");
    }
    if certs.iter().any(|cert| cert.store == Store::My) {
        found.push("Signeringssertifikatet ligger igjen.");
    }
    match entries {
        Some(entries) => {
            let noted_thumbprint = entries.iter().rev().find_map(|entry| match entry {
                Entry::Thumbprint(value) => Some(value.as_str()),
                _ => None,
            });
            let noted_package = entries.iter().rev().find_map(|entry| match entry {
                Entry::Published(value) => Some(value),
                _ => None,
            });
            if trusted.is_some() && noted_thumbprint != trusted {
                found.push("Sertifikatet er ikke det oppryddingsregisteret noterte.");
            }
            if packages.len() == 1 && noted_package != packages.first() {
                found.push("Driverpakken er ikke den oppryddingsregisteret noterte.");
            }
            if entries.last() != Some(&Entry::Done(Step::Package)) {
                found.push("Installasjonen ble ikke fullført.");
            }
        }
        None => found.push("Oppryddingsregisteret mangler eller kan ikke leses."),
    }
    found
}

pub enum Status {
    Ready,
    NothingInstalled,
    Incomplete(Vec<&'static str>),
}

pub fn verify(sys: &dyn System) -> Res<Status> {
    let snapshot = sys.inf_snapshot()?;
    let packages = sys.ours(&snapshot);
    let certs = sys.certs()?;
    if packages.is_empty() && certs.is_empty() && !sys.root_exists()? {
        return Ok(Status::NothingInstalled);
    }
    let entries = sys.entries()?;
    let found = problems(&packages, &certs, entries.as_deref());
    Ok(if found.is_empty() { Status::Ready } else { Status::Incomplete(found) })
}

pub fn install(sys: &mut dyn System) -> Res<()> {
    if !matches!(verify(sys)?, Status::NothingInstalled) {
        return Err("Det ligger noe igjen fra en tidligere kjøring. Kjør opprydding først.".into());
    }
    match install_steps(sys) {
        Ok(()) => Ok(()),
        Err(error) => match remove(sys) {
            Ok(()) => Err(format!("{error} Det som var lagt til, er fjernet igjen.")),
            Err(cleanup) => Err(format!("{error} Oppryddingen ble ikke fullført: {cleanup}")),
        },
    }
}

fn install_steps(sys: &mut dyn System) -> Res<()> {
    let before = sys.inf_snapshot()?;
    sys.prepare_root()?;
    sys.prepare_work()?;

    sys.note(Entry::Intent(Step::Sign))?;
    let thumbprint = sys.make_signed_catalog()?;
    sys.note(Entry::Thumbprint(thumbprint))?;

    sys.note(Entry::Intent(Step::Trust))?;
    sys.add_trust()?;
    sys.note(Entry::Done(Step::Trust))?;

    sys.note(Entry::Intent(Step::Package))?;
    sys.add_package()?;
    let after = sys.inf_snapshot()?;
    let ours = sys.ours(&after);
    let [published] = ours.as_slice() else {
        return Err("Windows la ikke til driverpakken nøyaktig én gang.".into());
    };
    sys.note(Entry::Published(published.clone()))?;
    sys.remove_work()?;

    if !damaged(&before, &after, &ours).is_empty() {
        return Err("En annen driverpakke ble endret under installasjonen.".into());
    }
    sys.note(Entry::Done(Step::Package))?;
    match verify(sys)? {
        Status::Ready => Ok(()),
        Status::NothingInstalled | Status::Incomplete(_) => {
            Err("Kontrollen etter installasjonen fant feil.".into())
        }
    }
}

/// Safe to run any number of times. Removal of trust does not depend on removal
/// of the package, and nothing is forced.
pub fn remove(sys: &mut dyn System) -> Res<()> {
    if sys.restore_running()? {
        return Err("En restore kjører. Ingenting er fjernet.".into());
    }
    sys.prepare_root()?;
    let before = sys.inf_snapshot()?;
    let ours = sys.ours(&before);
    let mut errors = Vec::new();

    match ours.as_slice() {
        [] => {}
        [published] => {
            if let Err(error) = remove_one_package(sys, published) {
                errors.push(error);
            }
        }
        _ => errors.push("Flere driverpakker er like. Programmet gjetter ikke, og ingen av dem er fjernet.".to_owned()),
    }

    let certs = sys
        .note(Entry::Intent(Step::RemoveCerts))
        .and_then(|()| sys.remove_certs())
        .and_then(|()| sys.note(Entry::Done(Step::RemoveCerts)));
    if let Err(error) = certs {
        errors.push(error);
    }
    if let Err(error) = sys.remove_work() {
        errors.push(error);
    }

    let after = sys.inf_snapshot()?;
    if !damaged(&before, &after, &ours).is_empty() {
        errors.push("En annen driverpakke ble endret under oppryddingen.".to_owned());
    }
    if !sys.ours(&after).is_empty() || !sys.certs()?.is_empty() {
        errors.push("Noe ligger fortsatt igjen.".to_owned());
    }
    if !errors.is_empty() {
        return Err(errors.join(" "));
    }
    sys.remove_root()
}

fn remove_one_package(sys: &mut dyn System, published: &str) -> Res<()> {
    if sys.device_present_on(published)? {
        return Err("Mac-en bruker fortsatt driveren. Koble fra Mac-en og kjør oppryddingen på nytt.".into());
    }
    sys.note(Entry::Intent(Step::RemoveNodes))?;
    sys.remove_absent_nodes(published)?;
    sys.note(Entry::Done(Step::RemoveNodes))?;
    sys.note(Entry::Intent(Step::RemovePackage))?;
    if let Err(error) = sys.remove_package(published) {
        sys.note(Entry::Failed(Step::RemovePackage))?;
        return Err(error);
    }
    sys.note(Entry::Done(Step::RemovePackage))
}

#[cfg(test)]
mod tests {
    use super::*;

    const THUMB: &str = "0123456789ABCDEF0123456789ABCDEF01234567";
    const OUR_HASH: &str = "ours";

    /// Holds what Windows would hold, and fails or crashes on request.
    #[derive(Default)]
    struct Fake {
        root: bool,
        work: bool,
        infs: BTreeMap<String, String>,
        certs: Vec<CertEntry>,
        entries: Vec<Entry>,
        device_present: bool,
        restore_running: bool,
        removed_nodes: usize,
        fail: Option<&'static str>,
        /// Counts down at every action. At zero the process has "died".
        crash_after: Option<usize>,
    }

    impl Fake {
        fn with_apple() -> Self {
            let mut fake = Fake::default();
            fake.infs.insert("oem1.inf".into(), "apple".into());
            fake
        }

        fn act(&mut self, name: &'static str) -> Res<()> {
            if let Some(left) = self.crash_after {
                if left == 0 {
                    return Err("crashed".into());
                }
                self.crash_after = Some(left - 1);
            }
            if self.fail == Some(name) {
                return Err(format!("{name} failed."));
            }
            Ok(())
        }

        fn nothing_left(&self) -> bool {
            !self.root
                && !self.work
                && self.certs.is_empty()
                && self.infs.values().all(|hash| hash != OUR_HASH)
        }
    }

    impl System for Fake {
        fn root_exists(&self) -> Res<bool> {
            Ok(self.root)
        }
        fn prepare_root(&mut self) -> Res<()> {
            self.act("prepare_root")?;
            self.root = true;
            Ok(())
        }
        fn prepare_work(&mut self) -> Res<()> {
            self.act("prepare_work")?;
            self.work = true;
            Ok(())
        }
        fn make_signed_catalog(&mut self) -> Res<String> {
            self.act("make_signed_catalog")?;
            Ok(THUMB.into())
        }
        fn add_trust(&mut self) -> Res<()> {
            self.act("add_trust")?;
            for store in [Store::Root, Store::TrustedPublisher] {
                self.certs.push(CertEntry { store, thumbprint: THUMB.into(), has_key: false });
            }
            Ok(())
        }
        fn add_package(&mut self) -> Res<()> {
            self.act("add_package")?;
            self.infs.insert("oem7.inf".into(), OUR_HASH.into());
            Ok(())
        }
        fn remove_work(&mut self) -> Res<()> {
            self.act("remove_work")?;
            self.work = false;
            Ok(())
        }
        fn remove_root(&mut self) -> Res<()> {
            self.act("remove_root")?;
            self.root = false;
            self.entries.clear();
            Ok(())
        }
        fn note(&mut self, entry: Entry) -> Res<()> {
            self.act("note")?;
            self.entries.push(entry);
            Ok(())
        }
        fn entries(&self) -> Res<Option<Vec<Entry>>> {
            Ok(self.root.then(|| self.entries.clone()))
        }
        fn inf_snapshot(&self) -> Res<BTreeMap<String, String>> {
            Ok(self.infs.clone())
        }
        fn ours(&self, snapshot: &BTreeMap<String, String>) -> Vec<String> {
            snapshot
                .iter()
                .filter(|(_, hash)| *hash == OUR_HASH)
                .map(|(name, _)| name.clone())
                .collect()
        }
        fn certs(&self) -> Res<Vec<CertEntry>> {
            Ok(self.certs.clone())
        }
        fn device_present_on(&self, _published: &str) -> Res<bool> {
            Ok(self.device_present)
        }
        fn remove_absent_nodes(&mut self, _published: &str) -> Res<()> {
            self.act("remove_absent_nodes")?;
            self.removed_nodes += 1;
            Ok(())
        }
        fn remove_package(&mut self, published: &str) -> Res<()> {
            self.act("remove_package")?;
            self.infs.remove(published);
            Ok(())
        }
        fn remove_certs(&mut self) -> Res<()> {
            self.act("remove_certs")?;
            self.certs.clear();
            Ok(())
        }
        fn restore_running(&self) -> Res<bool> {
            Ok(self.restore_running)
        }
    }

    #[test]
    fn install_ends_ready_and_remove_leaves_nothing() {
        let mut fake = Fake::with_apple();
        install(&mut fake).unwrap();
        assert!(matches!(verify(&fake).unwrap(), Status::Ready));
        assert!(!fake.work, "the catalog folder is gone after install");
        remove(&mut fake).unwrap();
        assert!(fake.nothing_left());
        assert_eq!(fake.infs.get("oem1.inf").map(String::as_str), Some("apple"));
        assert!(matches!(verify(&fake).unwrap(), Status::NothingInstalled));
    }

    #[test]
    fn a_crash_at_any_point_can_be_cleaned_up() {
        let mut crash_after = 0;
        loop {
            let mut fake = Fake::with_apple();
            fake.crash_after = Some(crash_after);
            let result = install_steps(&mut fake);
            fake.crash_after = None;
            if result.is_ok() {
                assert!(crash_after > 5, "the loop must have crashed at every step");
                break;
            }
            assert!(!matches!(verify(&fake).unwrap(), Status::Ready), "crash {crash_after}");
            remove(&mut fake).unwrap();
            assert!(fake.nothing_left(), "crash {crash_after}");
            assert!(fake.infs.contains_key("oem1.inf"));
            crash_after += 1;
        }
    }

    #[test]
    fn a_failed_step_is_undone_without_retrying() {
        for step in ["make_signed_catalog", "add_trust", "add_package"] {
            let mut fake = Fake::with_apple();
            fake.fail = Some(step);
            let error = install(&mut fake).unwrap_err();
            assert!(error.contains("fjernet igjen"), "{step}: {error}");
            assert!(fake.nothing_left(), "{step}");
        }
    }

    #[test]
    fn leftovers_stop_a_new_install() {
        let mut fake = Fake::with_apple();
        fake.root = true;
        assert!(install(&mut fake).unwrap_err().contains("opprydding"));
    }

    #[test]
    fn removing_twice_is_fine() {
        let mut fake = Fake::with_apple();
        remove(&mut fake).unwrap();
        remove(&mut fake).unwrap();
        assert!(fake.nothing_left());
    }

    #[test]
    fn a_running_restore_stops_removal_before_anything_changes() {
        let mut fake = Fake::with_apple();
        install(&mut fake).unwrap();
        fake.restore_running = true;
        assert!(remove(&mut fake).is_err());
        assert!(matches!(verify(&fake).unwrap(), Status::Ready));
    }

    #[test]
    fn a_connected_mac_keeps_the_package_but_not_the_trust() {
        let mut fake = Fake::with_apple();
        install(&mut fake).unwrap();
        fake.device_present = true;
        assert!(remove(&mut fake).unwrap_err().contains("Koble fra"));
        assert_eq!(fake.removed_nodes, 0);
        assert!(fake.infs.contains_key("oem7.inf"));
        assert!(fake.certs.is_empty());

        fake.device_present = false;
        remove(&mut fake).unwrap();
        assert!(fake.nothing_left());
    }

    #[test]
    fn trust_is_removed_even_if_the_package_will_not_go() {
        let mut fake = Fake::with_apple();
        install(&mut fake).unwrap();
        fake.fail = Some("remove_package");
        assert!(remove(&mut fake).is_err());
        assert!(fake.certs.is_empty());
        assert!(fake.root, "the journal stays until everything is gone");
    }

    #[test]
    fn two_identical_packages_are_left_alone() {
        let mut fake = Fake::with_apple();
        fake.infs.insert("oem7.inf".into(), OUR_HASH.into());
        fake.infs.insert("oem8.inf".into(), OUR_HASH.into());
        assert!(remove(&mut fake).unwrap_err().contains("gjetter ikke"));
        assert_eq!(fake.infs.len(), 3);
    }

    #[test]
    fn same_name_with_another_hash_is_not_ours() {
        let mut fake = Fake::with_apple();
        fake.infs.insert("oem9.inf".into(), "same original name, other content".into());
        remove(&mut fake).unwrap();
        assert!(fake.infs.contains_key("oem9.inf"));
    }

    #[test]
    fn a_changed_foreign_package_is_reported() {
        let before = BTreeMap::from([
            ("oem1.inf".to_owned(), "a".to_owned()),
            ("oem2.inf".to_owned(), "b".to_owned()),
            ("oem3.inf".to_owned(), OUR_HASH.to_owned()),
        ]);
        let after = BTreeMap::from([("oem1.inf".to_owned(), "changed".to_owned())]);
        assert_eq!(damaged(&before, &after, &["oem3.inf".to_owned()]), vec!["oem1.inf", "oem2.inf"]);
    }

    #[test]
    fn readiness_needs_the_noted_thumbprint_in_both_stores_and_no_key() {
        let packages = vec!["oem7.inf".to_owned()];
        let cert = |store, thumbprint: &str, has_key| CertEntry { store, thumbprint: thumbprint.into(), has_key };
        let good = vec![cert(Store::Root, THUMB, false), cert(Store::TrustedPublisher, THUMB, false)];
        let entries = vec![
            Entry::Thumbprint(THUMB.into()),
            Entry::Published("oem7.inf".into()),
            Entry::Done(Step::Package),
        ];
        let all = Some(entries.as_slice());
        assert!(problems(&packages, &good, all).is_empty());

        assert!(!problems(&packages, &good[..1], all).is_empty());
        assert!(!problems(&packages, &good, None).is_empty());
        assert!(!problems(&[], &good, all).is_empty());
        assert!(!problems(&packages, &good, Some(&entries[..2])).is_empty());

        let other = "F".repeat(40);
        let mixed = vec![cert(Store::Root, THUMB, false), cert(Store::TrustedPublisher, &other, false)];
        assert!(!problems(&packages, &mixed, all).is_empty());
        let wrong = vec![cert(Store::Root, &other, false), cert(Store::TrustedPublisher, &other, false)];
        assert!(!problems(&packages, &wrong, all).is_empty());
        let keyed = vec![cert(Store::Root, THUMB, true), cert(Store::TrustedPublisher, THUMB, false)];
        assert!(!problems(&packages, &keyed, all).is_empty());
        let signing_left = vec![
            cert(Store::Root, THUMB, false),
            cert(Store::TrustedPublisher, THUMB, false),
            cert(Store::My, THUMB, false),
        ];
        assert!(!problems(&packages, &signing_left, all).is_empty());
    }
}
