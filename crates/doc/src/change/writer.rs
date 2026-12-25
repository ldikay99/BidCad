//! A whole drawing written in slices, so that a huge one does not hold up whoever is drawing. The
//! writer has the drawing as it was when it started (its parts are shared, so that costs nothing);
//! edits made between two slices never get into the text.
//!
//! The text is a [`Change`] that starts from [`nothing`]: [`Change::between`] of the two holds the
//! same.

use std::collections::VecDeque;

use super::*;

/// What is still to be written, from the front.
enum Job {
    Text(&'static str),
    /// The same before a list, whose first entry has no comma before it.
    List(&'static str),
    Layout(usize),
    Block(String),
    /// Objects from this chunk and this place in it on.
    Items(EntityStore, usize, usize),
    Table(usize),
}

pub struct Writer {
    d: Arc<Drawing>,
    empty: Drawing,
    jobs: VecDeque<Job>,
    /// Whether a comma belongs before the next layout, block or table.
    more: bool,
}

impl std::fmt::Debug for Writer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Writer({} jobs)", self.jobs.len())
    }
}

impl Writer {
    pub fn new(d: Arc<Drawing>) -> Writer {
        let mut jobs = VecDeque::from([Job::Text("{")]);
        if !d.model.is_empty() {
            jobs.push_back(Job::Text("\"model\":"));
            objects(&mut jobs, &d.model);
            jobs.push_back(Job::Text(","));
        }
        if !d.layouts.is_empty() {
            jobs.push_back(Job::List("\"layouts\":["));
            jobs.extend((0..d.layouts.len()).map(Job::Layout));
            jobs.push_back(Job::Text("],"));
        }
        if !d.blocks.is_empty() {
            jobs.push_back(Job::List("\"blocks\":{"));
            jobs.extend(d.blocks.keys().cloned().map(Job::Block));
            jobs.push_back(Job::Text("},"));
        }
        jobs.push_back(Job::List("\"tables\":{"));
        jobs.extend((0..TABLES.len()).map(Job::Table));
        jobs.push_back(Job::Text("}}"));
        Writer { d, empty: nothing(), jobs, more: false }
    }

    /// Writes about `most` bytes more to `out`; true when that was the end. A single object, or one
    /// of the tables, is never cut and may be longer. The digests of the objects are worked out on
    /// the way, so [`Drawing::digest`] is quick afterwards.
    pub fn write(&mut self, out: &mut String, most: usize) -> Fit<bool> {
        let end = out.len().saturating_add(most.max(1));
        while out.len() < end {
            let Some(job) = self.jobs.pop_front() else { return Ok(true) };
            self.job(job, out, end)?;
        }
        Ok(self.jobs.is_empty())
    }

    fn job(&mut self, job: Job, out: &mut String, end: usize) -> Fit {
        match job {
            Job::Text(t) => out.push_str(t),
            Job::List(t) => {
                out.push_str(t);
                self.more = false;
            }
            Job::Layout(i) => {
                let Some(l) = self.d.layouts.get(i) else { return Ok(()) };
                let def = text(&value(&[l])?)?;
                let store = l.entities.clone();
                self.comma(out);
                self.part(out, &def, &store);
            }
            Job::Block(key) => {
                let Some(b) = self.d.blocks.get(&key).cloned() else { return Ok(()) };
                self.comma(out);
                out.push_str(&text(&key)?);
                out.push(':');
                self.part(out, &text(&Value::Array(vec![block_value(&b)?]))?, &b.entities);
            }
            Job::Items(store, chunk, from) => {
                let Some((_, items)) = store.chunk_slices().nth(chunk) else { return Ok(()) };
                for (at, e) in items.iter().enumerate().skip(from) {
                    if out.len() >= end {
                        self.jobs.push_front(Job::Items(store.clone(), chunk, at));
                        return Ok(());
                    }
                    if (chunk, at) != (0, 0) {
                        out.push(',');
                    }
                    out.push_str(&text(&Item::New(e.clone()))?);
                }
                store.warm(chunk);
                self.jobs.push_front(Job::Items(store.clone(), chunk + 1, 0));
            }
            Job::Table(i) => {
                let Some(t) = TABLES.get(i).filter(|t| !(t.same)(&self.empty, &self.d)) else { return Ok(()) };
                if let Some(p) = patch::diff(&(t.get)(&self.empty)?, &(t.get)(&self.d)?, &Ways::default()) {
                    self.comma(out);
                    out.push_str(&format!("\"{}\":{}", t.name, text(&p)?));
                }
            }
        }
        Ok(())
    }

    fn comma(&mut self, out: &mut String) {
        if std::mem::replace(&mut self.more, true) {
            out.push(',');
        }
    }

    /// A layout or block: its definition, and its objects still to come.
    fn part(&mut self, out: &mut String, def: &str, store: &EntityStore) {
        out.push_str("{\"def\":");
        out.push_str(def);
        if store.is_empty() {
            out.push('}');
            return;
        }
        out.push_str(",\"objects\":");
        let mut jobs = VecDeque::new();
        objects(&mut jobs, store);
        jobs.push_back(Job::Text("}"));
        jobs.append(&mut self.jobs);
        self.jobs = jobs;
    }
}

fn text<T: Serialize + ?Sized>(v: &T) -> Fit<String> {
    serde_json::to_string(v).map_err(|e| Misfit(e.to_string()))
}

fn objects(jobs: &mut VecDeque<Job>, store: &EntityStore) {
    jobs.extend([Job::Text("{\"placed\":[{\"items\":["), Job::Items(store.clone(), 0, 0), Job::Text("]}]}")]);
}
