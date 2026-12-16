// Dependency checks adapted from VODKA 0.7.1 host/sendprep.rs.
// One conservative split. Keep the submit mutex across both groups.
use crate::object::This;
use std::sync::OnceLock;
const CUT_RUN: usize = 10;
const CUT_TITLE_WRITE: usize = 11;
const CUT_READ_REFRESH: usize = 12;
const CUT_READ_FILL: usize = 13;
const CUT_READ_HOST: usize = 14;
const CUT_READ_COPY: usize = 15;
// Read kinds of a list's steps.
const K_REFRESH: u8 = 0;
const K_FILL: u8 = 1;
const K_HOST: u8 = 2;
const K_COPY: u8 = 3;

/// What a title list's host lists do at submission, as the checks need it.
#[derive(Default)]
struct Summary {
    weight: u64,
    /// A step that may write title memory anywhere.
    run: bool,
    /// What its steps read: (copy for a refresh, else 0; from; to; kind).
    reads: Vec<(usize, usize, usize, u8)>,
    /// What it writes for later preparation to see: shaders' declared
    /// writes, read-backs, card copies (owner, from, to; owner 0 matches
    /// every copy).
    writes: Vec<(usize, usize, usize)>,
    /// Title memory its buffer copies write (from, to).
    title_writes: Vec<(usize, usize)>,
}

/// Resource keys only, collected across all title lists in the call.
type TextureWrites = Vec<usize>;

/// The summary of `hosts` (one title list's host lists). With `line` (the
/// flights' writes in the air, joined, and by copy), what planning may take
/// to the card is counted among the writes: copies that meet the flights'
/// writes, and the bytes other copies' flights write under a refresh (a
/// refresh followed by card copies closes them as that copy's writes).
fn summary(
    hosts: &[&super::HostList],
    line: Option<(&[(usize, usize)], &[(usize, usize, usize)])>,
    textures: &mut TextureWrites,
) -> Summary {
    use super::Step;
    let mut s = Summary::default();
    for h in hosts {
        let d = h.deferred();
        // HostList::wrote would lock again and clone every host texture.
        textures.extend(d.wrote.keys().copied());
        s.weight += 1;
        for step in &d.copies {
            s.weight += 1;
            match step {
                &Step::Copy(dst, src, len, _) => {
                    s.weight += (len >> 16) as u64;
                    s.reads.push((0, src, src + len, K_COPY));
                    s.reads.push((0, dst, dst + len, K_COPY));
                    s.title_writes.push((dst, dst + len));
                    // A copy may move to the card when it meets a flight.
                    s.writes.push((0, dst, dst + len));
                }
                &Step::Fill(_, src, len, _) => {
                    s.weight += (len >> 16) as u64;
                    s.reads.push((0, src, src + len, K_FILL));
                }
                &Step::HostRead(src, len, _) => s.reads.push((0, src, src + len, K_HOST)),
                Step::Refresh(copy, address, len, _) | Step::Exact(copy, address, len, _) => {
                    let (from, to) = (*address, *address + *len);
                    let mine = std::sync::Arc::as_ptr(copy) as usize;
                    s.reads.push((mine, from, to, K_REFRESH));
                    if matches!(step, Step::Refresh(..))
                        && let Some((w, by)) = line
                        && super::touches_other(w, by, mine, from, to)
                    {
                        // This may update a GPU-visible copy during
                        // preparation, ahead of every list in the group.
                        s.title_writes.push((from, to));
                        for &(o, a, b) in by.iter().filter(|&&(o, a, b)| o != mine && a < to && from < b) {
                            s.writes.push((o, a.max(from), b.min(to)));
                        }
                    }
                }
                Step::GpuWrite(copy, address, len) => {
                    s.writes.push((std::sync::Arc::as_ptr(copy) as usize, *address, *address + *len));
                }
                Step::Run(_) => s.run = true,
                Step::Host(_) => {}
            }
        }
        s.writes.extend(d.writes.iter().map(|&(at, _, len)| (0, at, at.saturating_add(len))));
        for &(_, at, [row, rows, pitch]) in d.backs.iter() {
            if row > 0 && rows > 0 {
                let span = rows.saturating_sub(1).saturating_mul(pitch).saturating_add(row);
                s.writes.push((0, at, at.saturating_add(span)));
            }
        }
    }
    s
}

/// The prefix's writes and reads, joined, for the checks of what follows.
#[derive(Default)]
struct Prefix {
    written: Vec<(usize, usize)>,
    by_copy: Vec<(usize, usize, usize)>,
    read: Vec<(usize, usize)>,
}

impl Prefix {
    fn take(&mut self, summaries: &[Summary]) {
        let writes = || summaries.iter().flat_map(|s| s.writes.iter().copied());
        super::join_ranges(&mut self.written, writes().map(|(_, a, b)| (a, b)));
        super::join_copy_ranges(&mut self.by_copy, writes());
        super::join_ranges(
            &mut self.read,
            summaries.iter().flat_map(|s| s.reads.iter().map(|&(_, a, b, _)| (a, b))),
        );
    }
}

/// Whether `copy`'s refresh of `[from, to)` meets a write of another copy
/// (owner 0, a read-back or a card copy of unknown copy, is another to every
/// copy: a copy is never at address 0).
fn meets_other(p: &Prefix, copy: usize, from: usize, to: usize) -> bool {
    super::touches_other(&p.written, &p.by_copy, copy, from, to)
}

/// Why `rest` is not closed against the prefix `p`, if it is not.
fn rest_reason(p: &Prefix, rest: &[Summary]) -> Option<usize> {
    if rest.iter().any(|s| s.run) {
        return Some(CUT_RUN);
    }
    if rest.iter().flat_map(|s| s.title_writes.iter()).any(|&(a, b)| super::touches(&p.read, a, b)) {
        return Some(CUT_TITLE_WRITE);
    }
    if p.written.is_empty() {
        return None;
    }
    for s in rest {
        for &(copy, a, b, kind) in &s.reads {
            let hit = match kind {
                K_REFRESH => meets_other(p, copy, a, b),
                _ => super::touches(&p.written, a, b),
            };
            if hit {
                return Some(match kind {
                    K_REFRESH => CUT_READ_REFRESH,
                    K_FILL => CUT_READ_FILL,
                    K_HOST => CUT_READ_HOST,
                    _ => CUT_READ_COPY,
                });
            }
        }
    }
    None
}
fn quick_weight(lists: &[This], threshold: u64) -> u64 {
    use super::Step;
    let mut total = 0u64;
    for &l in lists {
        for h in crate::list::host_lists_of(l) {
            let d = h.deferred();
            total += 1 + d.copies.len() as u64;
            if total >= threshold {
                return total;
            }
            for step in &d.copies {
                match step {
                    &Step::Copy(_, _, len, _) | &Step::Fill(_, _, len, _) => {
                        total += (len >> 16) as u64;
                        if total >= threshold {
                            return total;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    total
}
fn boundary(sums: &[Summary]) -> Option<usize> {
    let n = sums.len();
    if n < 2 {
        return None;
    }
    let total: u64 = sums.iter().map(|s| s.weight).sum();
    let lo = total / 4;
    let hi = total.saturating_mul(3) / 4;
    let mut mid = 0usize;
    let mut at = 0u64;
    let mut in_window = Vec::new();
    for (i, s) in sums.iter().enumerate().take(n - 1) {
        at += s.weight;
        if at >= total / 2 && mid == 0 {
            mid = i;
        }
        if at >= lo && at <= hi {
            in_window.push(i);
        }
    }
    if in_window.is_empty() {
        in_window.push(mid);
    } else {
        in_window.sort_unstable_by_key(|&i| i.abs_diff(mid));
    }
    for &i in in_window.iter().take(12) {
        let mut prefix = Prefix::default();
        prefix.take(&sums[..=i]);
        if rest_reason(&prefix, &sums[i + 1..]).is_none() {
            return Some(i + 1);
        }
    }
    None
}

pub(crate) fn execute(host: &super::Host, lists: &[This], queue: usize) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    if lists.len()<2 || !*ON.get_or_init(|| std::env::var("LARP_SEND_AS_PREPARED").as_deref()==Ok("1"))
        || quick_weight(lists,256)<256 {return false;}
    let mut seen=super::FastSet::<This>::default();
    if lists.iter().any(|&l| l.is_null() || !seen.insert(l) || crate::list::has_setup_sync(l)) {return false;}
    super::late_threads();
    host.sweep(true);
    // Acquire both retirement guards before taking submitted, never underneath it.
    let first=super::enter_submit_guard();
    let second=super::enter_submit_guard();
    let lock=host.submitted.lock().unwrap_or_else(|e|e.into_inner());
    let (written,by_copy)={let line=super::line();(line.written.clone(),line.by_copy.clone())};
    let mut textures=Vec::new();
    let sums:Vec<_>=lists.iter().map(|&l|summary(&crate::list::host_lists_of(l),Some((&written,&by_copy)),&mut textures)).collect();
    let cut=boundary(&sums).filter(|_|!crate::copyback::buffers::will_copy(&textures));
    let (left,right)=lists.split_at(cut.unwrap_or(lists.len()));
    let (taken,order)=crate::list::detach(left);
    let lock=host.execute_group(taken,order,queue,first,lock);
    if !right.is_empty(){
        let (taken,order)=crate::list::detach(right);
        drop(host.execute_group(taken,order,queue,second,lock));
    }
    true
}
