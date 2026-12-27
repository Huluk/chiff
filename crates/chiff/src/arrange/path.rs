//! The cheapest way through a tune where a choice costs more after others.

/// How many ways are followed at once.
const WAYS: usize = 64;

/// How far back ways may differ, in places: what was chosen before is settled.
const OPEN: usize = 32;

/// What was chosen so far on one way.
#[derive(Clone)]
struct Way<M> {
    cost: f64,
    memory: M,
    /// The choices of the last places, after those settled.
    recent: Vec<usize>,
}

/// The choices on one way before a place.
pub(super) struct Chosen<'a> {
    settled: &'a [usize],
    recent: &'a [usize],
}

impl Chosen<'_> {
    /// That at place `at`.
    pub(super) fn at(&self, at: usize) -> Option<usize> {
        match at.checked_sub(self.settled.len()) {
            None => Some(self.settled[at]),
            Some(at) => self.recent.get(at).copied(),
        }
    }
}

/// The choice at each of `places`, of as many as `places` says it has, so that
/// all together cost little, the first of equals. `step` says what choice `of`
/// a place costs after a way with its memory and choices, and what is
/// remembered then. Follows the [`WAYS`] cheapest at a time, so it takes time
/// in proportion to the places.
pub(super) fn cheapest<M: Clone + Default>(
    places: &[usize],
    step: impl Fn(usize, usize, &M, &Chosen) -> (f64, M),
) -> Vec<usize> {
    let mut settled: Vec<usize> = Vec::new();
    let mut ways = vec![Way {
        cost: 0.0,
        memory: M::default(),
        recent: Vec::new(),
    }];
    for (place, &count) in places.iter().enumerate() {
        // Each way on, by its cost, with the way before and the choice.
        let mut on: Vec<(f64, usize, usize, M)> = Vec::new();
        for (from, way) in ways.iter().enumerate() {
            let chosen = Chosen {
                settled: &settled,
                recent: &way.recent,
            };
            on.extend((0..count).map(|choice| {
                let (cost, memory) = step(place, choice, &way.memory, &chosen);
                (way.cost + cost, from, choice, memory)
            }));
        }
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        on.truncate(WAYS);
        let next = on.into_iter().map(|(cost, from, choice, memory)| {
            let mut recent = Vec::with_capacity(OPEN + 1);
            recent.extend_from_slice(&ways[from].recent);
            recent.push(choice);
            Way {
                cost,
                memory,
                recent,
            }
        });
        ways = next.collect();
        if ways.first().is_some_and(|best| best.recent.len() > OPEN) {
            let first = ways[0].recent[0];
            settled.push(first);
            ways.retain(|way| way.recent[0] == first);
            ways.iter_mut().for_each(|way| {
                way.recent.remove(0);
            });
        }
    }
    if let Some(best) = ways.into_iter().next() {
        settled.extend(best.recent);
    }
    settled
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cheap choice now that makes all others dear is not taken, and a choice
    /// long ago is still known.
    #[test]
    fn looks_ahead_and_back() {
        let costs = |place: usize, choice: usize, before: &usize, chosen: &Chosen| {
            let own = [0.5, 0.0][choice];
            let after = if *before == 1 { 0.4 } else { 0.0 };
            let long_ago = place.checked_sub(50).and_then(|at| chosen.at(at));
            let same = if long_ago == Some(choice) { 3.0 } else { 0.0 };
            (own + after + same, choice)
        };
        let ways = cheapest(&[2; 100], costs);
        assert_eq!(ways.len(), 100);
        assert!((50..100).all(|at| ways[at] != ways[at - 50]));
        assert_eq!(
            cheapest(&[2; 3], |_, c, _: &(), _| ([1.0, 1.0][c], ())),
            [0; 3]
        );
        assert!(cheapest(&[], |_, _, _: &(), _| (0.0, ())).is_empty());
    }
}
