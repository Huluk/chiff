//! Where measured and fitted values come from, and the gate that keeps
//! them to what their licences and splits allow.
//!
//! - A stage sees only the rows its purpose admits ([`select`]): fits
//!   train rows (and rows without a split, which the manifest allows a
//!   person's file only where its corpus has no split) of corpora whose
//!   licence the recipe's target admits; checks also the validation rows
//!   of singers the recipe's inputs name for the check; reports
//!   validation rows. No stage sees test rows.
//! - A fitted value ([`Fitted`]) carries the union of its rows'
//!   provenance; [`Provenance::admit`] refuses to write it where its
//!   licences do not allow, where it comes from validation or test rows,
//!   or, where a corpus's singers are people (`speakers yes`), from fewer
//!   than [`MIN_PEOPLE`] people. Corpora of instruments alone are exempt.
//! - Fits per person ([`PerPerson`]) are meant to become a value to write
//!   through [`PerPerson::aggregate`]; kept, they go to the cache's
//!   `private/`. The types guard against a slip, not against a recipe that
//!   takes one person's value out ([`PerPerson::iter`], [`Fitted::value`])
//!   and wraps it with a group's provenance ([`Selection::fitted`]).
//!
//! The gate as a whole guards against accidents, not against a manifest
//! or recipe written to get around it.

use crate::licence::{Category, Target};
use crate::manifest::{Manifest, Row, Split};
use crate::{Result, fail};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The fewest people a value fitted to people's recordings may come from.
pub const MIN_PEOPLE: usize = 3;

/// What a stage uses rows for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Fitting values that may be written.
    Fit,
    /// Fitting again to compare with the shipped values; never written.
    Check,
    /// Measuring errors for a report.
    Report,
}

/// One row's measurement.
#[derive(Debug, Clone)]
pub struct Measured<M> {
    /// What the recipe measured.
    pub value: M,
    /// The file it was measured on.
    pub row: Row,
    manifest: Arc<Manifest>,
}

impl<M> Measured<M> {
    pub(crate) fn new(value: M, row: Row, manifest: Arc<Manifest>) -> Self {
        Measured {
            value,
            row,
            manifest,
        }
    }

    /// The corpus of the row.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// `corpus/singer` where the singer is a person.
    pub fn person(&self) -> Option<String> {
        person_key(&self.manifest, &self.row)
    }
}

fn person_key(m: &Manifest, row: &Row) -> Option<String> {
    let singer = row.singer.as_ref().filter(|_| m.speakers)?;
    Some(format!("{}/{singer}", m.corpus))
}

/// The rows of `all` that `purpose` admits for a recipe writing to
/// `target`; fits and checks use only corpora whose licence `target`
/// admits. For [`Purpose::Check`], `check_people` (`corpus/singer`) adds
/// those people's validation rows; each must have rows. Test rows are
/// never selected.
pub fn select<'a, M>(
    all: &'a [Measured<M>],
    target: Target,
    purpose: Purpose,
    check_people: &BTreeSet<String>,
) -> Result<Selection<'a, M>> {
    let admitted = |m: &Measured<M>| target.admits(&m.manifest.category);
    let fit = |m: &Measured<M>| admitted(m) && matches!(m.row.split, Split::Train | Split::None);
    let items: Vec<_> = all
        .iter()
        .filter(|m| match purpose {
            Purpose::Fit => fit(m),
            Purpose::Check => {
                fit(m)
                    || (admitted(m)
                        && m.row.split == Split::Validation
                        && m.person().is_some_and(|p| check_people.contains(&p)))
            }
            Purpose::Report => m.row.split == Split::Validation,
        })
        .collect();
    if purpose == Purpose::Check {
        let found: BTreeSet<String> = items.iter().filter_map(|m| m.person()).collect();
        if let Some(missing) = check_people.iter().find(|p| !found.contains(*p)) {
            return fail(format!(
                "no train or validation rows of {missing}, named for the check"
            ));
        }
    }
    Ok(Selection { items })
}

/// The measurements a stage may use.
#[derive(Debug)]
pub struct Selection<'a, M> {
    items: Vec<&'a Measured<M>>,
}

impl<M> Clone for Selection<'_, M> {
    fn clone(&self) -> Self {
        Selection {
            items: self.items.clone(),
        }
    }
}

impl<'a, M> Selection<'a, M> {
    /// The measurements.
    pub fn items(&self) -> &[&'a Measured<M>] {
        &self.items
    }

    /// The provenance of all of them.
    pub fn provenance(&self) -> Provenance {
        let mut p = Provenance::default();
        for m in &self.items {
            p.add(&m.manifest, &m.row);
        }
        p
    }

    /// `value`, fitted to these measurements.
    pub fn fitted<T>(&self, value: T) -> Fitted<T> {
        Fitted {
            value,
            provenance: self.provenance(),
        }
    }

    /// The measurements of each person (rows without one are left out).
    pub fn by_person(&self) -> PerPerson<Selection<'a, M>> {
        let mut map: BTreeMap<String, Selection<'a, M>> = BTreeMap::new();
        for m in &self.items {
            if let Some(p) = m.person() {
                map.entry(p)
                    .or_insert_with(|| Selection { items: Vec::new() })
                    .items
                    .push(m);
            }
        }
        PerPerson { map }
    }
}

/// A value fitted to measurements, with their provenance.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted<T> {
    value: T,
    provenance: Provenance,
}

impl<T> Fitted<T> {
    /// The value.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// Where it comes from.
    pub fn provenance(&self) -> &Provenance {
        &self.provenance
    }

    /// A value derived from this one alone.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Fitted<U> {
        Fitted {
            value: f(self.value),
            provenance: self.provenance,
        }
    }
}

/// One value per person (`corpus/singer`).
#[derive(Debug, Clone)]
pub struct PerPerson<T> {
    map: BTreeMap<String, T>,
}

impl<T> PerPerson<T> {
    /// Each person's value.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &T)> {
        self.map.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// How many people.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Whether there is nobody.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// `f` of each person's value.
    pub fn try_map<U>(self, mut f: impl FnMut(&str, T) -> Result<U>) -> Result<PerPerson<U>> {
        let mut map = BTreeMap::new();
        for (k, v) in self.map {
            let u = f(&k, v)?;
            map.insert(k, u);
        }
        Ok(PerPerson { map })
    }
}

impl<T> PerPerson<Fitted<T>> {
    /// One value for the group from each person's fit (a median, say);
    /// refused below [`MIN_PEOPLE`].
    pub fn aggregate<U>(&self, f: impl FnOnce(&[&T]) -> U) -> Result<Fitted<U>> {
        if self.map.len() < MIN_PEOPLE {
            return fail(format!(
                "{} people; a group value needs at least {MIN_PEOPLE}",
                self.map.len()
            ));
        }
        let values: Vec<&T> = self.map.values().map(|f| &f.value).collect();
        let mut provenance = Provenance::default();
        for fitted in self.map.values() {
            provenance.union(&fitted.provenance)?;
        }
        Ok(Fitted {
            value: f(&values),
            provenance,
        })
    }
}

/// The corpora behind a value, with what of each was used.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Provenance {
    corpora: BTreeMap<String, CorpusUse>,
}

/// What of one corpus a value comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct CorpusUse {
    /// From the manifest.
    pub title: String,
    /// From the manifest.
    pub source: String,
    /// From the manifest.
    pub licence: String,
    /// From the manifest.
    pub credit: String,
    /// From the manifest.
    pub category: Category,
    /// From the manifest: whether its singers are people.
    pub speakers: bool,
    /// The splits of the rows used.
    pub splits: BTreeSet<Split>,
    /// The people of the rows used.
    pub people: BTreeSet<String>,
    /// The rows used, by path.
    pub rows: BTreeSet<String>,
}

impl CorpusUse {
    fn same_corpus(&self, other: &CorpusUse) -> bool {
        (
            &self.title,
            &self.source,
            &self.licence,
            &self.credit,
            &self.category,
            self.speakers,
        ) == (
            &other.title,
            &other.source,
            &other.licence,
            &other.credit,
            &other.category,
            other.speakers,
        )
    }
}

impl Provenance {
    fn add(&mut self, m: &Manifest, row: &Row) {
        let used = self
            .corpora
            .entry(m.corpus.clone())
            .or_insert_with(|| CorpusUse {
                title: m.title.clone(),
                source: m.source.clone(),
                licence: m.licence.clone(),
                credit: m.credit.clone(),
                category: m.category.clone(),
                speakers: m.speakers,
                splits: BTreeSet::new(),
                people: BTreeSet::new(),
                rows: BTreeSet::new(),
            });
        used.splits.insert(row.split);
        used.people.extend(person_key(m, row));
        used.rows.insert(row.path.clone());
    }

    /// Adds `other`'s corpora and rows; refused where a corpus of one name
    /// differs in its title, source, licence, credit or category.
    pub fn union(&mut self, other: &Provenance) -> Result<()> {
        for (name, theirs) in &other.corpora {
            if self
                .corpora
                .get(name)
                .is_some_and(|ours| !ours.same_corpus(theirs))
            {
                return fail(format!("two corpora named {name} with different terms"));
            }
        }
        for (name, theirs) in &other.corpora {
            match self.corpora.get_mut(name) {
                None => {
                    self.corpora.insert(name.clone(), theirs.clone());
                }
                Some(ours) => {
                    ours.splits.extend(theirs.splits.iter().copied());
                    ours.people.extend(theirs.people.iter().cloned());
                    ours.rows.extend(theirs.rows.iter().cloned());
                }
            }
        }
        Ok(())
    }

    /// Each corpus by name.
    pub fn corpora(&self) -> impl Iterator<Item = (&str, &CorpusUse)> {
        self.corpora.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// How many people.
    pub fn people(&self) -> usize {
        self.corpora.values().map(|c| c.people.len()).sum()
    }

    /// Whether a value of this provenance may be written to `target`:
    /// refused for a licence the target does not admit, for validation and
    /// test rows, and for fewer than [`MIN_PEOPLE`] people where a corpus's
    /// singers are people (corpora of instruments alone are exempt).
    pub fn admit(&self, target: Target) -> Result<()> {
        if self.corpora.is_empty() {
            return fail("no data behind the value");
        }
        for (name, used) in &self.corpora {
            if !target.admits(&used.category) {
                return fail(format!(
                    "{name} ({}) may not be written to {target:?}",
                    used.category
                ));
            }
            if let Some(split) = used
                .splits
                .iter()
                .find(|s| matches!(s, Split::Validation | Split::Test))
            {
                return fail(format!("{name}: {split} rows may not be written"));
            }
        }
        let people = self.people();
        if self.corpora.values().any(|c| c.speakers) && people < MIN_PEOPLE {
            return fail(format!(
                "{people} people; a written value needs at least {MIN_PEOPLE}"
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::manifest::tests::text;

    pub(crate) fn measured(
        category: &str,
        licence: &str,
        rows: &[(&str, &str, &str)],
    ) -> Vec<Measured<f64>> {
        let m = Arc::new(Manifest::parse(&text(category, licence, rows)).unwrap());
        m.rows
            .iter()
            .map(|r| Measured::new(1.0, r.clone(), m.clone()))
            .collect()
    }

    fn paths<'a, M>(s: &Selection<'a, M>) -> Vec<&'a str> {
        s.items().iter().map(|m| m.row.path.as_str()).collect()
    }

    #[test]
    fn purposes_admit_their_rows() {
        let all = measured(
            "permissive",
            "CC BY 4.0",
            &[
                ("a", "s1", "train"),
                ("b", "s2", "validation"),
                ("c", "s3", "test"),
                ("d", "-", "-"),
            ],
        );
        let none = BTreeSet::new();
        assert_eq!(
            paths(&select(&all, Target::Chiff, Purpose::Fit, &none).unwrap()),
            ["a", "d"]
        );
        assert_eq!(
            paths(&select(&all, Target::Chiff, Purpose::Report, &none).unwrap()),
            ["b"]
        );
        let legacy = BTreeSet::from(["toy/s2".to_string()]);
        assert_eq!(
            paths(&select(&all, Target::Chiff, Purpose::Check, &legacy).unwrap()),
            ["a", "b", "d"]
        );
        let test_only = BTreeSet::from(["toy/s3".to_string()]);
        assert!(select(&all, Target::Chiff, Purpose::Check, &test_only).is_err());
        let typo = BTreeSet::from(["toy/s9".to_string()]);
        assert!(select(&all, Target::Chiff, Purpose::Check, &typo).is_err());

        let nc = measured(
            "non-commercial",
            "CC BY-NC 4.0",
            &[("a", "s1", "train"), ("b", "s1", "validation")],
        );
        assert!(
            select(&nc, Target::Chiff, Purpose::Fit, &none)
                .unwrap()
                .items()
                .is_empty()
        );
        assert_eq!(
            paths(&select(&nc, Target::Chiff, Purpose::Report, &none).unwrap()),
            ["b"]
        );
        let named = BTreeSet::from(["toy/s1".to_string()]);
        assert!(select(&nc, Target::Chiff, Purpose::Check, &named).is_err());
        let nc = select(&nc, Target::Chiff, Purpose::Report, &none)
            .unwrap()
            .provenance();
        assert!(nc.admit(Target::Chiff).is_err());
        assert!(nc.admit(Target::ShareAlikeData).is_err());

        let sa = measured("share-alike", "CC BY-SA 4.0", &[("a", "s1", "train")]);
        assert!(
            select(&sa, Target::Chiff, Purpose::Fit, &none)
                .unwrap()
                .items()
                .is_empty()
        );
        assert!(select(&sa, Target::Chiff, Purpose::Check, &named).is_err());
        assert_eq!(
            paths(&select(&sa, Target::ShareAlikeData, Purpose::Fit, &none).unwrap()),
            ["a"]
        );
    }

    #[test]
    fn writing_needs_licence_no_test_rows_and_a_group() {
        let rows = [
            ("a", "s1", "train"),
            ("b", "s2", "train"),
            ("c", "s3", "train"),
            ("d", "s4", "test"),
        ];
        let all = measured("permissive", "CC BY 4.0", &rows);
        let none = BTreeSet::new();
        let fit = select(&all, Target::Chiff, Purpose::Fit, &none).unwrap();
        assert!(fit.provenance().admit(Target::Chiff).is_ok());
        let two = select(&all[..2], Target::Chiff, Purpose::Fit, &none).unwrap();
        assert!(two.provenance().admit(Target::Chiff).is_err(), "two people");
        let validation = measured(
            "permissive",
            "CC BY 4.0",
            &rows.map(|(path, singer, _)| (path, singer, "validation")),
        );
        let validation = select(&validation, Target::Chiff, Purpose::Report, &none).unwrap();
        assert!(validation.provenance().admit(Target::Chiff).is_err());
        let nobody = measured("permissive", "CC0", &[("a", "-", "train")]);
        let nobody = select(&nobody, Target::Chiff, Purpose::Fit, &none).unwrap();
        assert!(
            nobody.provenance().admit(Target::Chiff).is_err(),
            "speakers, nobody"
        );
        let instrument = Arc::new(
            Manifest::parse(
                &text("permissive", "CC0", &[("a", "-", "train")])
                    .replace("#speakers\tyes", "#speakers\tno"),
            )
            .unwrap(),
        );
        let instrument = [Measured::new(1.0, instrument.rows[0].clone(), instrument)];
        let instrument = select(&instrument, Target::Chiff, Purpose::Fit, &none).unwrap();
        assert!(instrument.provenance().admit(Target::Chiff).is_ok());

        let sa = measured("share-alike", "CC BY-SA 4.0", &rows[..3]);
        let sa = select(&sa, Target::ShareAlikeData, Purpose::Fit, &none)
            .unwrap()
            .provenance();
        assert!(sa.admit(Target::Chiff).is_err());
        assert!(sa.admit(Target::ShareAlikeData).is_ok());
    }

    #[test]
    fn per_person_fits_reach_a_written_value_only_as_a_group() {
        let all = measured(
            "permissive",
            "CC0",
            &[
                ("a", "s1", "train"),
                ("b", "s1", "train"),
                ("c", "s2", "train"),
            ],
        );
        let fit = select(&all, Target::Chiff, Purpose::Fit, &BTreeSet::new()).unwrap();
        let each = fit
            .by_person()
            .try_map(|_, s| Ok(s.fitted(s.items().len())))
            .unwrap();
        assert_eq!(each.len(), 2);
        assert!(each.aggregate(|v| v.len()).is_err());
        let (_, one) = each.iter().next().unwrap();
        assert!(one.provenance().admit(Target::Chiff).is_err());

        let all = measured(
            "permissive",
            "CC0",
            &[
                ("a", "s1", "train"),
                ("b", "s1", "train"),
                ("c", "s2", "train"),
                ("d", "s3", "train"),
            ],
        );
        let fit = select(&all, Target::Chiff, Purpose::Fit, &BTreeSet::new()).unwrap();
        let each = fit
            .by_person()
            .try_map(|_, s| Ok(s.fitted(s.items().len())))
            .unwrap();
        let group = each
            .aggregate(|v| v.iter().copied().sum::<usize>())
            .unwrap();
        assert_eq!(*group.value(), 4);
        assert_eq!(group.provenance(), &fit.provenance());
        assert!(group.provenance().admit(Target::Chiff).is_ok());
    }

    #[test]
    fn union_counts_rows_once_and_refuses_another_corpus_of_one_name() {
        let all = measured(
            "permissive",
            "CC0",
            &[("a", "s1", "train"), ("b", "s2", "train")],
        );
        let none = BTreeSet::new();
        let mut p = select(&all, Target::Chiff, Purpose::Fit, &none)
            .unwrap()
            .provenance();
        let same = p.clone();
        p.union(&same).unwrap();
        assert_eq!(p, same);
        let one = select(&all[..1], Target::Chiff, Purpose::Fit, &none)
            .unwrap()
            .provenance();
        let mut q = select(&all[1..], Target::Chiff, Purpose::Fit, &none)
            .unwrap()
            .provenance();
        q.union(&one).unwrap();
        assert_eq!(q, same);
        let nc = measured(
            "non-commercial",
            "CC BY-NC 4.0",
            &[("c", "s3", "validation")],
        );
        let nc = select(&nc, Target::Chiff, Purpose::Report, &none)
            .unwrap()
            .provenance();
        assert!(p.union(&nc).is_err());
    }
}
