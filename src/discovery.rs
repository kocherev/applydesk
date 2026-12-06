//! Read-only employer feeds. Search terms and profile information stay local.
use super::{Job, clean_url, date, discover_greenhouse, greenhouse_key, parse_job, public_get};
use serde::Deserialize;
use std::{collections::HashSet, fmt, thread};
use url::Url;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum JobKey {
    Greenhouse {
        board: String,
        post: String,
        eu: bool,
    },
    Ashby {
        board: String,
        post: String,
    },
}

impl JobKey {
    pub(super) fn greenhouse(board: &str, post: &str, eu: bool) -> Self {
        Self::Greenhouse {
            board: board.to_owned(),
            post: post.to_owned(),
            eu,
        }
    }

    fn parse(key: &str) -> Result<Self, String> {
        let mut parts = key.split(':');
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(provider @ ("gh" | "gh-eu")), Some(board), Some(post), None)
                if valid_board(board)
                    && (1..=24).contains(&post.len())
                    && post.bytes().all(|c| c.is_ascii_digit()) =>
            {
                Ok(Self::greenhouse(board, post, provider == "gh-eu"))
            }
            (Some("ashby"), Some(board), Some(post), None)
                if valid_board(board) && valid_uuid(post) =>
            {
                Ok(Self::Ashby {
                    board: board.into(),
                    post: post.to_ascii_lowercase(),
                })
            }
            _ => Err("Select a public employer posting with a valid source ID.".into()),
        }
    }
}

impl fmt::Display for JobKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Greenhouse { board, post, eu } => {
                let provider = if *eu { "gh-eu" } else { "gh" };
                write!(f, "{provider}:{board}:{post}")
            }
            Self::Ashby { board, post } => write!(f, "ashby:{board}:{post}"),
        }
    }
}

fn valid_board(board: &str) -> bool {
    (1..=80).contains(&board.len())
        && board
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn valid_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

pub(super) fn greenhouse_host(eu: bool) -> &'static str {
    if eu {
        "boards-api.eu.greenhouse.io"
    } else {
        "boards-api.greenhouse.io"
    }
}

pub(super) fn greenhouse_url_key(url: &str) -> Result<JobKey, String> {
    let (board, post) = greenhouse_key(url)?;
    let eu = clean_url(url)?
        .host_str()
        .is_some_and(|host| host.contains(".eu."));
    Ok(JobKey::greenhouse(&board, &post, eu))
}

pub(super) fn same_post(saved: &Job, incoming: &Job) -> bool {
    if saved.id == incoming.id {
        // An old EU row may still carry the same string as a modern global ID.
        return !incoming.id.starts_with("gh:")
            || !matches!(
                greenhouse_url_key(&saved.url),
                Ok(JobKey::Greenhouse { eu: true, .. })
            );
    }
    if saved.id.starts_with("url:") && incoming.id.starts_with("ashby:") {
        return key_from_url(&saved.url).is_ok_and(|key| key.to_string() == incoming.id);
    }
    // Earlier versions keyed both regions as gh. Only migrate with an EU URL witness.
    incoming.id.starts_with("gh-eu:")
        && saved.id.strip_prefix("gh:") == incoming.id.strip_prefix("gh-eu:")
        && greenhouse_url_key(&saved.url).is_ok_and(|key| key.to_string() == incoming.id)
}

pub(super) fn key_from_url(url: &str) -> Result<JobKey, String> {
    if let Ok(key) = greenhouse_url_key(url) {
        return Ok(key);
    }
    let url = clean_url(url)?;
    let (board, post, _) = ashby_route(&url).ok_or("Unrecognized posting URL.")?;
    Ok(JobKey::Ashby {
        board: board.into(),
        post: post.to_ascii_lowercase(),
    })
}

/// Accept an exact ATS-hosted URL. Employer vanity URLs use search or manual entry.
pub fn import_posting_url(url: &str) -> Result<Job, String> {
    let key = key_from_url(url)
        .map_err(|_| "Use a Greenhouse or Ashby posting link, or choose Manual.".to_string())?;
    match key {
        JobKey::Greenhouse { .. } => super::import_greenhouse(url),
        JobKey::Ashby { .. } => import_discovered(&key.to_string()),
    }
}

/// Resolve the canonical Job.id from a search result. Employer display URLs may be custom.
/// The Ashby public API provides a list, so re-read it to confirm the selected ID is still listed.
pub fn import_discovered(canonical_job_id: &str) -> Result<Job, String> {
    import_with(canonical_job_id, public_get)
}

fn import_with(
    canonical_job_id: &str,
    get: impl FnOnce(&str) -> Result<Vec<u8>, String>,
) -> Result<Job, String> {
    let key = JobKey::parse(canonical_job_id)?;
    match &key {
        JobKey::Greenhouse { board, post, eu } => {
            let host = greenhouse_host(*eu);
            let endpoint = format!("https://{host}/v1/boards/{board}/jobs/{post}?questions=true");
            let mut job = parse_job(&get(&endpoint)?, board, post)?;
            job.id = key.to_string();
            Ok(job)
        }
        JobKey::Ashby { board, .. } => parse_ashby_board(&get(&ashby_endpoint(board))?, board)?
            .into_iter()
            .find(|job| job.id.eq_ignore_ascii_case(canonical_job_id))
            .ok_or_else(|| {
                "This posting is no longer listed on the employer’s Ashby board.".into()
            }),
    }
}

fn ashby_route(url: &Url) -> Option<(&str, &str, bool)> {
    if url.host_str()? != "jobs.ashbyhq.com" {
        return None;
    }
    let mut parts = url
        .path()
        .trim_end_matches('/')
        .strip_prefix('/')?
        .split('/');
    let (board, post) = (parts.next()?, parts.next()?);
    if !valid_board(board) || !valid_uuid(post) {
        return None;
    }
    let application = match parts.next() {
        None => false,
        Some("application" | "apply") => true,
        _ => return None,
    };
    parts.next().is_none().then_some((board, post, application))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AshbyPost {
    title: String,
    id: Option<String>,
    is_listed: Option<bool>,
    location: Option<String>,
    #[serde(default)]
    secondary_locations: Vec<AshbyLocation>,
    workplace_type: Option<String>,
    job_url: String,
    apply_url: Option<String>,
    published_at: Option<String>,
}

#[derive(Deserialize)]
struct AshbyLocation {
    location: Option<String>,
}

impl AshbyPost {
    fn into_job(self, board: &str) -> Option<Job> {
        if self.is_listed != Some(true) || self.title.trim().is_empty() {
            return None;
        }
        let url = clean_url(&self.job_url).ok()?;
        let (tenant, id, application) = ashby_route(&url)?;
        if tenant != board
            || application
            || self
                .id
                .as_ref()
                .is_some_and(|x| !x.eq_ignore_ascii_case(id))
        {
            return None;
        }
        // Only use a form on this exact board and posting. The verified listing itself
        // remains a safe manual route if the employer supplies no valid direct form.
        let apply = self
            .apply_url
            .as_deref()
            .and_then(|link| clean_url(link).ok())
            .filter(|link| {
                ashby_route(link)
                    .is_some_and(|(b, p, form)| b == board && p.eq_ignore_ascii_case(id) && form)
            });
        let mut locations = Vec::new();
        for name in self.location.into_iter().chain(
            self.secondary_locations
                .into_iter()
                .filter_map(|l| l.location),
        ) {
            if !name.trim().is_empty() && !locations.contains(&name) {
                locations.push(name);
            }
        }
        Some(Job {
            id: format!("ashby:{board}:{}", id.to_ascii_lowercase()),
            company: if board == "linear" {
                "Linear".into()
            } else {
                board.into()
            },
            title: self.title,
            location: locations.join(" • "),
            apply_url: apply.unwrap_or_else(|| url.clone()).into(),
            url: url.into(),
            workplace_type: self.workplace_type.unwrap_or_default(),
            last_published: self.published_at.unwrap_or_default(),
            first_seen: date(),
            ..Job::default()
        })
    }
}

pub fn discover_ashby(board: &str) -> Result<Vec<Job>, String> {
    if !valid_board(board) {
        return Err("Enter a valid Ashby board name.".into());
    }
    parse_ashby_board(&public_get(&ashby_endpoint(board))?, board)
}

fn ashby_endpoint(board: &str) -> String {
    format!("https://api.ashbyhq.com/posting-api/job-board/{board}")
}

fn parse_ashby_board(data: &[u8], board: &str) -> Result<Vec<Job>, String> {
    #[derive(Deserialize)]
    struct Board {
        jobs: Vec<AshbyPost>,
    }
    let data: Board =
        serde_json::from_slice(data).map_err(|_| "Could not read the public Ashby board.")?;
    Ok(data
        .jobs
        .into_iter()
        .filter_map(|post| post.into_job(board))
        .collect())
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum LocationMatch {
    Matched,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct DiscoveryHit {
    pub job: Job,
    pub location_match: LocationMatch,
}

pub const PAGE_SIZE: usize = 30;

#[derive(Clone, Debug)]
pub struct DiscoveryResults {
    hits: Vec<DiscoveryHit>,
    pub source_errors: Vec<String>,
}

impl DiscoveryResults {
    pub fn len(&self) -> usize {
        self.hits.len()
    }

    /// Reuse this snapshot when paging. A page never re-fetches an employer.
    pub fn page(&self, offset: usize) -> &[DiscoveryHit] {
        let start = offset.min(self.len());
        &self.hits[start..self.len().min(start.saturating_add(PAGE_SIZE))]
    }
}

fn words(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_phrase(text: &str, phrase: &str) -> bool {
    !phrase.is_empty() && format!(" {text} ").contains(&format!(" {phrase} "))
}

fn role_matches(query: &str, title: &str) -> bool {
    let title = words(title);
    if query == "product designer" {
        return [
            "product designer",
            "ux designer",
            "user experience designer",
            "interaction designer",
            "ui ux designer",
        ]
        .iter()
        .any(|alias| has_phrase(&title, alias));
    }
    query
        .split_whitespace()
        .all(|word| has_phrase(&title, word))
}

fn bay_area(target: &str) -> bool {
    matches!(
        target,
        "san francisco"
            | "san francisco ca"
            | "san francisco bay area"
            | "sf"
            | "sf bay area"
            | "bay area"
    )
}

// Restrict inferred geography to known aliases. Keep other ambiguous labels visible.
const BAY_CITIES: &[&str] = &[
    "san francisco",
    "sf bay area",
    "palo alto",
    "santa clara",
    "oakland",
    "san jose",
];
const OTHER_CITIES: &[&str] = &[
    "tel aviv", "berlin", "london", "new york", "paris", "dublin", "austin", "seattle", "toronto",
];

fn starts_place(place: &str, city: &str) -> bool {
    place == city
        || place
            .strip_prefix(city)
            .is_some_and(|tail| tail.starts_with(' '))
}

fn location_match(target: &str, job: &Job) -> Option<LocationMatch> {
    let looking_bay = bay_area(target);
    let known_target = BAY_CITIES
        .iter()
        .chain(OTHER_CITIES)
        .find(|city| starts_place(target, city));
    let places = job.location.split(['•', ';']).map(words);
    let mut ambiguous = false;
    for place in places {
        if looking_bay {
            // "San Jose, Costa Rica" and "San Francisco de Macorís" are different places.
            if matches!(place.as_str(), "san francisco bay area" | "sf bay area")
                || BAY_CITIES.iter().any(|city| {
                    place.strip_prefix(city).is_some_and(|suffix| {
                        matches!(
                            suffix,
                            " ca"
                                | " california"
                                | " ca usa"
                                | " ca united states"
                                | " california united states"
                                | " california usa"
                                | " bay area"
                        )
                    })
                })
                || place == "san francisco"
            {
                return Some(LocationMatch::Matched);
            }
        } else if target != "remote" && starts_place(&place, target) {
            return Some(LocationMatch::Matched);
        }
        let remote_area = matches!(
            place.as_str(),
            "remote united states"
                | "united states remote"
                | "us remote"
                | "remote us"
                | "remote usa"
                | "remote north america"
        ) || (job.workplace_type.eq_ignore_ascii_case("remote")
            && matches!(
                place.as_str(),
                "north america" | "united states" | "us" | "usa"
            ));
        if looking_bay && remote_area {
            return Some(LocationMatch::Matched);
        }
        let named_place = BAY_CITIES
            .iter()
            .chain(OTHER_CITIES)
            .find(|city| starts_place(&place, city));
        let known_other = named_place.is_some()
            && ((looking_bay && named_place.is_some_and(|city| !BAY_CITIES.contains(city)))
                || (known_target.is_some() && named_place != known_target));
        ambiguous |= !known_other
            || has_phrase(&place, "remote")
            || job.workplace_type.eq_ignore_ascii_case("remote");
    }
    ambiguous.then_some(LocationMatch::Unknown)
}

#[derive(Clone, Copy)]
enum Starter {
    Greenhouse(&'static str),
    Ashby(&'static str),
}

impl Starter {
    fn load(self) -> (&'static str, Result<Vec<Job>, String>) {
        match self {
            Self::Greenhouse(board) => (board, discover_greenhouse(board, "")),
            Self::Ashby(board) => (board, discover_ashby(board)),
        }
    }
}

const STARTERS: [Starter; 8] = [
    Starter::Greenhouse("figma"),
    Starter::Greenhouse("stripe"),
    Starter::Greenhouse("datadog"),
    Starter::Greenhouse("cloudflare"),
    Starter::Greenhouse("duolingo"),
    Starter::Ashby("linear"),
    Starter::Ashby("notion"),
    Starter::Ashby("ramp"),
];

/// Search the curated employer boards. No role, location or profile is sent.
pub fn discover_starters(role: &str, location: &str) -> Result<DiscoveryResults, String> {
    let role = words(role);
    let location = words(location);
    if role.is_empty() || location.is_empty() {
        return Err("Enter a desired role and location.".into());
    }
    let boards = thread::scope(|s| {
        let handles = STARTERS.map(|source| s.spawn(move || source.load()));
        handles.map(|handle| {
            handle
                .join()
                .unwrap_or(("Starter board", Err("Lookup interrupted.".into())))
        })
    });
    collect_results(&role, &location, boards)
}

fn collect_results<const N: usize>(
    role: &str,
    location: &str,
    boards: [(&str, Result<Vec<Job>, String>); N],
) -> Result<DiscoveryResults, String> {
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    let mut source_errors = Vec::new();
    for (board, result) in boards {
        match result {
            Ok(jobs) => {
                for job in jobs {
                    if role_matches(role, &job.title)
                        && let Some(location_match) = location_match(location, &job)
                        && seen.insert(job.id.clone())
                    {
                        hits.push(DiscoveryHit {
                            job,
                            location_match,
                        });
                    }
                }
            }
            Err(error) => source_errors.push(format!("{board}: {error}")),
        }
    }
    if source_errors.len() == N {
        return Err(format!(
            "Couldn’t reach any of the {N} employer boards. Retry or add a role manually."
        ));
    }
    hits.sort_by(|a, b| {
        (a.location_match, &a.job.company, &a.job.title, &a.job.id).cmp(&(
            b.location_match,
            &b.job.company,
            &b.job.title,
            &b.job.id,
        ))
    });
    Ok(DiscoveryResults {
        hits,
        source_errors,
    })
}

#[cfg(test)]
pub fn fixture_results() -> DiscoveryResults {
    DiscoveryResults {
        hits: vec![DiscoveryHit {
            job: Job::manual("Engineer", "Fictional", "https://example.invalid/role").unwrap(),
            location_match: LocationMatch::Matched,
        }],
        source_errors: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Desk, Question, Stage, parse_greenhouse_board};
    use serde_json::{Value, json};

    const UUID: &str = "01234567-89ab-cdef-0123-456789abcdef";

    fn ashby_fixture() -> Value {
        json!({
            "id": UUID, "title":"Mobile Product Designer", "isListed":true,
            "location":"North America","workplaceType":"Remote", "secondaryLocations":[{"location":"Toronto"}],
            "publishedAt":"2026-08-03T01:00:00Z",
            "jobUrl":format!("https://jobs.ashbyhq.com/example/{UUID}"),
            "applyUrl":format!("https://jobs.ashbyhq.com/example/{UUID}/application")
        })
    }

    fn ashby_rows(rows: Vec<Value>) -> Vec<u8> {
        serde_json::to_vec(&json!({"jobs": rows})).unwrap()
    }

    fn gh_row(id: usize) -> Value {
        json!({
            "id": id, "title":"Product Designer", "company_name":"Example",
            "absolute_url":format!("https://careers.example.invalid/jobs?gh_jid={id}"),
            "location":{"name":"San Francisco, CA"},
            "first_published":"2025-03-01T00:00:00Z","updated_at":"2026-12-01T08:00:00Z"
        })
    }

    #[test]
    fn custom_greenhouse_selection_uses_verified_provider_identity() {
        let list = serde_json::to_vec(&json!({"jobs":[gh_row(42)]})).unwrap();
        let selected = parse_greenhouse_board(&list, "example", false, "designer")
            .unwrap()
            .pop()
            .unwrap();
        assert!(greenhouse_url_key(&selected.url).is_err());
        assert_eq!(selected.first_published, "2025-03-01T00:00:00Z");
        let detail = import_with(&selected.id, |url| {
            assert_eq!(
                url,
                "https://boards-api.greenhouse.io/v1/boards/example/jobs/42?questions=true"
            );
            let mut row = gh_row(42);
            row["questions"] = json!([{"label":"Work sample?", "required": true}]);
            Ok(serde_json::to_vec(&row).unwrap())
        })
        .unwrap();
        assert_eq!(detail.id, selected.id);
        assert_eq!(detail.url, selected.url);
        assert_eq!(detail.questions[0].label, "Work sample?");
    }

    #[test]
    fn region_is_part_of_the_lookup_and_eu_legacy_rows_migrate() {
        let url = "https://job-boards.eu.greenhouse.io/example/jobs/42";
        let key = greenhouse_url_key(url).unwrap().to_string();
        assert_eq!(key, "gh-eu:example:42");
        let imported = import_with(&key, |endpoint| {
            assert!(endpoint.starts_with("https://boards-api.eu.greenhouse.io/"));
            Ok(serde_json::to_vec(&gh_row(42)).unwrap())
        })
        .unwrap();
        let mut desk = Desk::default();
        let mut old = Job::manual("Role", "Example", url).unwrap();
        old.id = "gh:example:42".into();
        old.notes = "Keep".into();
        desk.upsert(old);
        desk.upsert(imported);
        assert_eq!(desk.jobs.len(), 1);
        assert_eq!(desk.jobs[0].notes, "Keep");
        assert_eq!(desk.jobs[0].id, key);
        let mut old_eu = Job::manual("EU role", "Example", url).unwrap();
        old_eu.id = "gh:example:42".into();
        let us = Job::manual(
            "US role",
            "Example",
            "https://boards.greenhouse.io/example/jobs/42",
        )
        .unwrap();
        assert!(!same_post(&old_eu, &us));
    }

    #[test]
    fn imported_dates_and_questions_survive_sparse_updates() {
        let mut desk = Desk::default();
        let mut rich = Job::manual(
            "Role",
            "Example",
            "https://boards.greenhouse.io/example/jobs/42",
        )
        .unwrap();
        rich.first_published = "2025-01-01".into();
        rich.notes = "Private note".into();
        rich.questions.push(Question {
            label: "Portfolio?".into(),
            required: true,
        });
        let i = desk.upsert(rich.clone());
        desk.set_stage(i, Stage::Applied);
        let mut sparse = Job {
            id: rich.id,
            title: "Revised title".into(),
            ..Default::default()
        };
        sparse.url = "https://careers.example.invalid/revised".into();
        desk.upsert(sparse);
        let saved = &desk.jobs[i];
        assert_eq!(saved.first_published, "2025-01-01");
        assert_eq!(saved.questions.len(), 1);
        assert_eq!(saved.notes, "Private note");
        assert_eq!(saved.title, "Revised title");
        assert_eq!(saved.stage, Stage::Applied);
    }

    #[test]
    fn ashby_checks_listing_identity_publication_and_form() {
        let row = ashby_fixture();
        let job = parse_ashby_board(&ashby_rows(vec![row.clone()]), "example")
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(job.id, format!("ashby:example:{UUID}"));
        assert!(job.first_published.is_empty() && job.updated_at.is_empty());
        assert_eq!(job.last_published, "2026-08-03T01:00:00Z");
        assert_eq!(job.apply_url, row["applyUrl"]);
        assert_eq!(job.url, row["jobUrl"]);
        assert!(job.location.contains("Toronto"));
        let mut no_id = row.clone();
        no_id.as_object_mut().unwrap().remove("id");
        let id_from_route = parse_ashby_board(&ashby_rows(vec![no_id]), "example").unwrap();
        assert_eq!(id_from_route[0].id, job.id);
        let mut hidden = row.clone();
        hidden["isListed"] = json!(false);
        let mut missing = row.clone();
        missing.as_object_mut().unwrap().remove("isListed");
        let mut wrong_id = row.clone();
        wrong_id["id"] = json!("01234567-89ab-cdef-0123-456789abcde0");
        let mut wrong_host = row.clone();
        wrong_host["jobUrl"] = json!(format!(
            "https://jobs.ashbyhq.com.example.invalid/example/{UUID}"
        ));
        let mut wrong_board = row.clone();
        wrong_board["jobUrl"] = json!(format!("https://jobs.ashbyhq.com/another/{UUID}"));
        let mut wrong_form = row;
        wrong_form["applyUrl"] = json!(format!(
            "https://jobs.ashbyhq.com/another/{UUID}/application"
        ));
        let jobs = parse_ashby_board(
            &ashby_rows(vec![
                hidden,
                missing,
                wrong_id,
                wrong_host,
                wrong_board,
                wrong_form,
            ]),
            "example",
        )
        .unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].apply_url, jobs[0].url);
    }

    #[test]
    fn ashby_selects_exact_listed_post_and_merges_old_manual_url() {
        let key = format!("ashby:example:{UUID}");
        let job = import_with(&key, |endpoint| {
            assert_eq!(
                endpoint,
                "https://api.ashbyhq.com/posting-api/job-board/example"
            );
            Ok(ashby_rows(vec![ashby_fixture()]))
        })
        .unwrap();
        assert_eq!(job.id, key);
        let mut old = Job::manual("My role", "Example", &job.apply_url).unwrap();
        old.id = format!("url:{}", old.url);
        old.notes = "User note".into();
        let mut desk = Desk::default();
        desk.upsert(old);
        desk.upsert(job);
        assert_eq!(desk.jobs.len(), 1);
        assert_eq!(desk.jobs[0].notes, "User note");
        let mut hidden = ashby_fixture();
        hidden["isListed"] = json!(false);
        assert!(import_with(&key, |_| Ok(ashby_rows(vec![hidden]))).is_err());
    }

    #[test]
    fn invalid_keys_never_start_a_request() {
        for key in [
            "gh:../x:42",
            "gh:ex:42?token=foo",
            "ashby:example:123",
            "ashby:https://example.invalid:123",
            "gh-eu:example:42:extra",
        ] {
            assert!(import_with(key, |_| panic!("unvalidated endpoint")).is_err());
        }
    }

    #[test]
    fn starter_search_keeps_page_31_and_exposes_partial_failures() {
        let rows: Vec<_> = (1..=35).map(gh_row).collect();
        let bytes = serde_json::to_vec(&json!({"jobs":rows})).unwrap();
        let mut jobs = parse_greenhouse_board(&bytes, "example", false, "designer").unwrap();
        jobs.push(jobs[0].clone());
        let results = collect_results(
            "product designer",
            "san francisco bay area",
            [("example", Ok(jobs)), ("other", Err("Timed out".into()))],
        )
        .unwrap();
        assert_eq!(results.len(), 35);
        assert_eq!(results.page(0).len(), 30);
        assert_eq!(results.page(30).len(), 5);
        assert_ne!(results.page(0)[0].job.id, results.page(30)[0].job.id);
        assert!(results.page(usize::MAX).is_empty());
        assert_eq!(results.source_errors, ["other: Timed out"]);
    }

    #[test]
    fn search_distinguishes_confirmed_cities_ambiguous_remote_and_known_mismatches() {
        let remote = Job {
            location: "North America".into(),
            workplace_type: "Remote".into(),
            ..Default::default()
        };
        assert_eq!(
            location_match("san francisco bay area", &remote),
            Some(LocationMatch::Matched)
        );
        for location in [
            "",
            "Remote",
            "Flexible",
            "North America • London",
            "US remote excluding CA",
        ] {
            let job = Job {
                location: location.into(),
                ..Default::default()
            };
            assert_eq!(
                location_match("san francisco", &job),
                Some(LocationMatch::Unknown),
                "{location}"
            );
        }
        assert_eq!(
            location_match(
                "san francisco",
                &Job {
                    location: "Tel Aviv, Israel".into(),
                    ..Default::default()
                }
            ),
            None
        );
        assert_eq!(
            location_match(
                "london",
                &Job {
                    location: "New York, NY".into(),
                    ..Default::default()
                }
            ),
            None
        );
        assert!(role_matches(
            "product designer",
            "Senior Interaction Designer"
        ));
        assert!(!role_matches("product designer", "Production Designer"));
    }

    #[test]
    fn empty_input_does_not_fetch_and_unavailable_boards_are_not_zero_matches() {
        assert!(discover_starters("  ", "London").is_err());
        assert!(discover_starters("Designer", " ").is_err());
        assert!(
            collect_results(
                "designer",
                "london",
                [
                    ("one", Err("offline".into())),
                    ("two", Err("offline".into()))
                ]
            )
            .is_err()
        );
        let empty = collect_results(
            "designer",
            "london",
            [("one", Ok(vec![])), ("two", Ok(vec![]))],
        )
        .unwrap();
        assert_eq!(empty.len(), 0);
        assert!(empty.source_errors.is_empty());
    }

    #[test]
    #[ignore = "Two public starter GETs. Uses a fictional role and location."]
    fn live_starter_search() {
        let results = discover_starters("product designer", "San Francisco Bay Area").unwrap();
        assert!(
            results.source_errors.is_empty(),
            "{:?}",
            results.source_errors
        );
        assert!(results.len() > 0);
        let matched = results
            .hits
            .iter()
            .filter(|hit| hit.location_match == LocationMatch::Matched)
            .count();
        assert!(matched > 0);
        println!(
            "Starter search: {} matched locations, {} unknown locations",
            matched,
            results.len() - matched
        );
    }

    #[test]
    #[ignore = "Two public Greenhouse GETs: list and one active Stripe detail"]
    fn live_stripe_custom_selection() {
        let jobs = discover_greenhouse("stripe", "").unwrap();
        let row = jobs
            .iter()
            .find(|j| clean_url(&j.url).unwrap().host_str() == Some("stripe.com"))
            .expect("active custom Stripe URL");
        let detail = import_discovered(&row.id).unwrap();
        assert_eq!(row.id, detail.id);
        assert!(!detail.questions.is_empty());
        println!(
            "Stripe: {} rows, selected {}, {} questions",
            jobs.len(),
            detail.id,
            detail.questions.len()
        );
    }

    #[test]
    #[ignore = "Two public Ashby GETs: list and listing reconfirmation"]
    fn live_ashby_selection() {
        let jobs = discover_ashby("linear").unwrap();
        let row = jobs
            .iter()
            .find(|j| j.title.contains("Product Designer"))
            .expect("listed designer");
        let detail = import_discovered(&row.id).unwrap();
        assert_eq!(row.id, detail.id);
        assert_eq!(key_from_url(&detail.apply_url).unwrap().to_string(), row.id);
        assert!(!detail.last_published.is_empty() && detail.first_published.is_empty());
        println!(
            "Linear: {} listed rows, selected {}, {}",
            jobs.len(),
            detail.id,
            detail.apply_url
        );
    }
}
