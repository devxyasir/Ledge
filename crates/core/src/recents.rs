//! Recent files, grouped the way people remember them: Today, Yesterday,
//! Earlier. Times are local seconds (see `date`), so the boundary is the
//! user's own midnight, not UTC's.
use crate::date::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecentGroup {
    Today,
    Yesterday,
    Earlier,
}

impl RecentGroup {
    pub fn label(self) -> &'static str {
        match self {
            RecentGroup::Today => "Today",
            RecentGroup::Yesterday => "Yesterday",
            RecentGroup::Earlier => "Earlier",
        }
    }
}

/// Which group a file last opened at `local` (local seconds) falls in,
/// seen from `now` (local seconds). A time in the future (clock skew, a
/// shortcut written ahead) counts as Today rather than vanishing.
pub fn group_of(local: i64, now: i64) -> RecentGroup {
    let day = Date::of(local).days();
    let today = Date::of(now).days();
    match today - day {
        i64::MIN..=0 => RecentGroup::Today,
        1 => RecentGroup::Yesterday,
        _ => RecentGroup::Earlier,
    }
}

/// Split newest-first `(name, path, local seconds)` entries into the three
/// groups, keeping the order inside each group and dropping empty groups.
/// At most `max` entries are shown across all groups.
pub fn grouped<T: Clone>(items: &[(T, i64)], now: i64, max: usize) -> Vec<(RecentGroup, Vec<T>)> {
    let mut out: Vec<(RecentGroup, Vec<T>)> = Vec::new();
    for (item, local) in items.iter().take(max) {
        let g = group_of(*local, now);
        match out.iter_mut().find(|(k, _)| *k == g) {
            Some((_, v)) => v.push(item.clone()),
            None => out.push((g, vec![item.clone()])),
        }
    }
    out.sort_by_key(|(g, _)| *g);
    out
}

/// Height the grouped section needs: a heading per group plus card rows.
pub fn section_height(groups: &[(RecentGroup, usize)], heading: f32, row: f32, per_row: usize) -> f32 {
    groups.iter().map(|(_, n)| heading + n.div_ceil(per_row.max(1)) as f32 * row).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::DAY;

    fn at(y: i32, m: u8, d: u8, secs: i64) -> i64 {
        Date::new(y, m, d).days() * DAY + secs
    }

    #[test]
    fn midnight_is_the_boundary() {
        // Half a minute past midnight: just before it is Yesterday,
        // exactly on it is Today.
        let now = at(2026, 12, 26, 30);
        assert_eq!(group_of(at(2026, 12, 25, DAY - 1), now), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 26, 0), now), RecentGroup::Today);
        assert_eq!(group_of(now, now), RecentGroup::Today);
    }

    #[test]
    fn yesterday_and_older() {
        let now = at(2026, 12, 26, 12 * 3600);
        assert_eq!(group_of(at(2026, 12, 25, 0), now), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 25, DAY - 1), now), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 24, DAY - 1), now), RecentGroup::Earlier);
        assert_eq!(group_of(at(2025, 1, 1, 0), now), RecentGroup::Earlier);
        // Month and year boundaries are just days.
        let jan1 = at(2027, 1, 1, 60);
        assert_eq!(group_of(at(2026, 12, 31, DAY - 60), jan1), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 30, 0), jan1), RecentGroup::Earlier);
    }

    #[test]
    fn a_future_time_is_today_not_missing() {
        let now = at(2026, 12, 26, 3600);
        assert_eq!(group_of(now + DAY, now), RecentGroup::Today);
    }

    #[test]
    fn grouping_keeps_order_caps_and_drops_empty() {
        let now = at(2026, 12, 26, 12 * 3600);
        let items: Vec<(&str, i64)> = vec![("a", at(2026, 12, 26, 11 * 3600)), ("b", at(2026, 12, 26, 9 * 3600)), ("c", at(2026, 12, 20, 9 * 3600)), ("d", at(2026, 12, 19, 9 * 3600))];
        let g = grouped(&items, now, 8);
        assert_eq!(g.len(), 2, "no Yesterday entries, no empty heading");
        assert_eq!(g[0], (RecentGroup::Today, vec!["a", "b"]));
        assert_eq!(g[1], (RecentGroup::Earlier, vec!["c", "d"]));
        // The cap is across groups, newest first.
        let g = grouped(&items, now, 3);
        assert_eq!(g.iter().map(|(_, v)| v.len()).sum::<usize>(), 3);
        assert_eq!(g[1].1, vec!["c"]);
        assert!(grouped::<&str>(&[], now, 8).is_empty());
    }

    #[test]
    fn section_height_counts_headings_and_rows() {
        let groups = [(RecentGroup::Today, 3), (RecentGroup::Earlier, 2)];
        assert_eq!(section_height(&groups, 26.0, 52.0, 2), 26.0 + 2.0 * 52.0 + 26.0 + 52.0);
        assert_eq!(section_height(&[], 26.0, 52.0, 2), 0.0);
    }
}
