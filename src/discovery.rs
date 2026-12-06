//! Read-only employer feeds. Search terms and profile information stay local.
use super::{Job, clean_url, date, discover_greenhouse, greenhouse_key, parse_job, public_get};
use chrono::{DateTime, NaiveDate, Utc};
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
    description_plain: Option<String>,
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
            description: self
                .description_plain
                .as_deref()
                .map(super::bounded_posting_text)
                .unwrap_or_default(),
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

fn normalize_role(s: &str) -> String {
    format!(" {} ", words(s))
        .replace(" fde ", " forward deployed engineer ")
        .replace(" fullstack ", " full stack ")
        .replace(" artificial intelligence ", " ai ")
        .trim()
        .to_owned()
}

fn role_matches(query: &str, title: &str) -> bool {
    let title = normalize_role(title);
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

// Only map known aliases; other labels remain visible as unverified.
const BAY_CITIES: &[&str] = &[
    "san francisco",
    "sf bay area",
    "palo alto",
    "santa clara",
    "oakland",
    "san jose",
];
const OTHER_CITIES: &[&str] = &[
    "tel aviv",
    "berlin",
    "london",
    "new york",
    "paris",
    "dublin",
    "austin",
    "seattle",
    "toronto",
    "miami",
    "boston",
    "chicago",
    "los angeles",
];

fn starts_place(place: &str, city: &str) -> bool {
    place == city
        || place
            .strip_prefix(city)
            .is_some_and(|tail| tail.starts_with(' '))
}

fn us_remote(place: &str, remote: bool) -> bool {
    matches!(
        place,
        "remote united states"
            | "united states remote"
            | "us remote"
            | "remote us"
            | "remote usa"
            | "usa remote"
            | "remote us only"
            | "us only remote"
            | "remote north america"
            | "north america remote"
    ) || (remote && matches!(place, "north america" | "united states" | "us" | "usa"))
}

fn exact_city(place: &str, target: &str) -> bool {
    if bay_area(target) {
        return matches!(
            place,
            "san francisco bay area" | "sf bay area" | "san francisco"
        ) || BAY_CITIES.iter().any(|city| {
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
        });
    }
    if matches!(
        target,
        "miami" | "miami fl" | "miami florida" | "miami fl us" | "miami fl usa"
    ) {
        return matches!(
            place,
            "miami"
                | "miami fl"
                | "miami florida"
                | "miami fl us"
                | "miami fl usa"
                | "miami fl united states"
                | "miami florida united states"
                | "miami florida usa"
        );
    }
    starts_place(place, target)
}

fn explicit_exclusion(place: &str, target: &str) -> bool {
    let padded = format!(" {place} ");
    let Some((_, banned)) = [
        " excluding ",
        " excludes ",
        " except for ",
        " except ",
        " not available in ",
        " not eligible in ",
        " not hiring in ",
    ]
    .iter()
    .find_map(|marker| padded.split_once(marker)) else {
        return false;
    };
    let aliases: &[&str] = if bay_area(target) {
        &["california", "ca", "san francisco", "sf bay area"]
    } else if starts_place(target, "miami") || matches!(target, "fl" | "florida") {
        &["florida", "fl", "miami"]
    } else {
        &[target]
    };
    aliases.iter().any(|alias| has_phrase(banned, alias))
}

fn normalize_location(input: &str) -> String {
    format!(" {} ", words(input))
        .replace(" u s a ", " usa ")
        .replace(" u s ", " us ")
        .trim()
        .to_owned()
}

/// Describe the source of an imported or manually added listing without reading its URL.
pub fn listing_source(job: &Job) -> &'static str {
    match JobKey::parse(&job.id) {
        Ok(JobKey::Greenhouse { .. }) => "Greenhouse",
        Ok(JobKey::Ashby { .. }) => "Ashby",
        Err(_) => "Manual entry",
    }
}

/// Verify the same title predicate used in discovery against a selected listing.
pub fn listing_title_matches(job: &Job, query: &str) -> bool {
    let query = normalize_role(query);
    !query.is_empty() && role_matches(&query, &job.title)
}

/// Verify listing location labels against a raw search value.
pub fn listing_location_match(job: &Job, query: &str) -> Option<LocationMatch> {
    let query = normalize_location(query);
    if query.is_empty() {
        return None;
    }
    location_match(&query, job)
}

// The labels describe what the posting supports, not a payroll or visa guarantee.
fn location_match(target: &str, job: &Job) -> Option<LocationMatch> {
    let looking_bay = bay_area(target);
    let remote_only = matches!(
        target,
        "remote" | "us remote" | "remote us" | "remote united states" | "united states remote"
    );
    let us_only = remote_only && target != "remote";
    let looking_miami = starts_place(target, "miami") || matches!(target, "fl" | "florida");
    let known_target = BAY_CITIES
        .iter()
        .chain(OTHER_CITIES)
        .find(|city| starts_place(target, city));
    let is_remote = job.workplace_type.eq_ignore_ascii_case("remote");
    let is_local = job.workplace_type.eq_ignore_ascii_case("hybrid")
        || job.workplace_type.eq_ignore_ascii_case("onsite");
    let mut ambiguous = false;
    let exclude_broad = job
        .location
        .split(['•', ';'])
        .map(normalize_location)
        .any(|place| explicit_exclusion(&place, target));
    for place in job.location.split(['•', ';']).map(normalize_location) {
        if explicit_exclusion(&place, target) || (exclude_broad && us_remote(&place, is_remote)) {
            continue;
        }
        let remote_label = has_phrase(&place, "remote");
        let explicitly_local = is_local
            || has_phrase(&place, "hybrid")
            || has_phrase(&place, "on site")
            || has_phrase(&place, "onsite")
            || has_phrase(&place, "commuting distance");
        let broad_us = !explicitly_local && us_remote(&place, is_remote);
        let worldwide = !explicitly_local && has_phrase(&place, "worldwide");
        let country_restricted = place.starts_with("remote ")
            && [
                "europe",
                "eu",
                "emea",
                "apac",
                "canada",
                "united kingdom",
                "uk",
            ]
            .iter()
            .any(|region| has_phrase(&place, region));
        if remote_only {
            if explicitly_local || (us_only && country_restricted) {
                continue;
            }
            if broad_us || worldwide || (!us_only && place == "remote") {
                return Some(LocationMatch::Matched);
            }
            ambiguous |= is_remote
                || remote_label
                || place.is_empty()
                || matches!(
                    place.as_str(),
                    "flexible" | "north america" | "united states"
                );
            continue;
        }
        if (looking_bay || looking_miami) && (broad_us || worldwide) {
            return Some(LocationMatch::Matched);
        }
        if !remote_label && exact_city(&place, target) {
            return Some(LocationMatch::Matched);
        }
        if country_restricted && (looking_bay || looking_miami) {
            continue;
        }
        if explicitly_local && (looking_bay || known_target.is_some()) {
            let cities = BAY_CITIES
                .iter()
                .chain(OTHER_CITIES)
                .filter(|city| has_phrase(&place, city))
                .collect::<Vec<_>>();
            let covers_target = cities.iter().any(|city| {
                (looking_bay && BAY_CITIES.contains(city)) || Some(*city) == known_target
            });
            if !cities.is_empty() && !covers_target {
                // A "remote" label does not override a specific commuting requirement.
                continue;
            }
        }
        // A US-wide label followed by an explicit exclusion is not positively matched.
        // Other unrecognized policies still remain visible for checking.
        let named_place = BAY_CITIES
            .iter()
            .chain(OTHER_CITIES)
            .find(|city| starts_place(&place, city));
        let known_other = named_place.is_some()
            && ((looking_bay && named_place.is_some_and(|city| !BAY_CITIES.contains(city)))
                || (known_target.is_some() && named_place != known_target));
        ambiguous |= !known_other || remote_label || is_remote;
    }
    ambiguous.then_some(LocationMatch::Unknown)
}

// Ashby documents publishedAt as "last published", not necessarily the first opening:
// https://developers.ashbyhq.com/docs/public-job-posting-api
// Never sort by updated_at or the day ApplyDesk first saw a posting.
fn publication_time(job: &Job) -> Option<DateTime<Utc>> {
    [&job.first_published, &job.last_published]
        .into_iter()
        .find_map(|stamp| {
            DateTime::parse_from_rfc3339(stamp)
                .ok()
                .map(|date| date.with_timezone(&Utc))
                .or_else(|| {
                    NaiveDate::parse_from_str(stamp, "%Y-%m-%d")
                        .ok()?
                        .and_hms_opt(0, 0, 0)
                        .map(|date| date.and_utc())
                })
        })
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
    let role = normalize_role(role);
    let location = normalize_location(location);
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
        a.location_match
            .cmp(&b.location_match)
            .then_with(|| publication_time(&b.job).cmp(&publication_time(&a.job)))
            .then_with(|| {
                (&a.job.company, &a.job.title, &a.job.id).cmp(&(
                    &b.job.company,
                    &b.job.title,
                    &b.job.id,
                ))
            })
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
            "descriptionPlain":"Build accessible employer-facing workflows.",
            "descriptionHtml":"<p>Do not read this field.</p>",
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
        assert_eq!(
            job.description,
            "Build accessible employer-facing workflows."
        );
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
            "Remote - San Francisco Bay Area",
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
    fn aliases_improve_recall_without_mixing_roles() {
        let job = |title: &str| Job {
            title: title.into(),
            ..Job::default()
        };
        assert!(listing_title_matches(
            &job("Senior FDE, Voice"),
            "Forward deployed engineer"
        ));
        assert!(listing_title_matches(
            &job("Forward-Deployed Engineer"),
            "FDE"
        ));
        assert!(!listing_title_matches(
            &job("Forward Deployed Product Manager"),
            "FDE"
        ));
        assert!(listing_title_matches(
            &job("Fullstack Engineer"),
            "Full Stack Engineer"
        ));
        assert!(listing_title_matches(
            &job("Artificial Intelligence Engineer"),
            "AI Engineer"
        ));
        assert!(!listing_title_matches(
            &job("Senior ML Engineer"),
            "AI Engineer"
        ));
        assert!(!listing_title_matches(&job("Senior ML Engineer"), "   "));
    }

    #[test]
    fn remote_location_uses_policy_not_city_name_or_workplace_shortcut() {
        let job = |loc: &str, workplace: &str| Job {
            location: loc.into(),
            workplace_type: workplace.into(),
            ..Job::default()
        };
        for label in ["U.S. Remote", "Remote (United States)", "United States"] {
            let domestic = job(label, "Remote");
            assert_eq!(
                listing_location_match(&domestic, "Miami, FL"),
                Some(LocationMatch::Matched),
                "{label}"
            );
            assert_eq!(
                listing_location_match(&domestic, "U.S. remote"),
                Some(LocationMatch::Matched),
                "{label}"
            );
        }
        for label in [
            "US Remote excluding FL and CA",
            "US remote; Not available in Florida",
            "Remote Canada",
            "Seattle, WA",
        ] {
            assert_eq!(
                listing_location_match(&job(label, ""), "Miami, FL"),
                None,
                "{label}"
            );
        }
        let commuting = job(
            "Remote - San Francisco (within commuting distance)",
            "Hybrid",
        );
        assert_eq!(listing_location_match(&commuting, "Remote"), None);
        assert_eq!(listing_location_match(&commuting, "Miami, FL"), None);
        assert_eq!(
            listing_location_match(&job("San Francisco", "OnSite"), "Remote"),
            None
        );
        assert_eq!(
            listing_location_match(&job("Remote - San Francisco", "Remote"), "Miami"),
            Some(LocationMatch::Unknown)
        );
        assert_eq!(
            listing_location_match(&job("Miami, Florida", "OnSite"), "Miami, FL"),
            Some(LocationMatch::Matched)
        );
        assert_ne!(
            listing_location_match(&job("Miami, Oklahoma", "OnSite"), "Miami, FL"),
            Some(LocationMatch::Matched)
        );
    }

    #[test]
    fn discovery_orders_true_publication_dates_but_not_edits_or_first_seen() {
        let row = |id: &str, first: &str, last: &str, edited: &str| Job {
            id: id.into(),
            title: "Engineer".into(),
            location: "Miami, FL".into(),
            first_published: first.into(),
            last_published: last.into(),
            updated_at: edited.into(),
            first_seen: "2099-01-01".into(),
            ..Job::default()
        };
        let results = collect_results(
            "engineer",
            "miami fl",
            [(
                "example",
                Ok(vec![
                    row("gh:example:1", "2025-01-01", "", "2026-12-06T23:59:00Z"),
                    row("gh:example:2", "", "", "2026-12-06T23:59:00Z"),
                    row("ashby:example:3", "", "2026-12-01T11:00:00-05:00", ""),
                    row("gh:example:4", "2026-12-01T15:00:00Z", "", ""),
                    row("ashby:example:5", "", "not-a-date", ""),
                ]),
            )],
        )
        .unwrap();
        let ids = results
            .page(0)
            .iter()
            .map(|hit| hit.job.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                "ashby:example:3",
                "gh:example:4",
                "gh:example:1",
                "ashby:example:5",
                "gh:example:2"
            ]
        );
        let unknown = &results.page(0)[4].job;
        assert!(unknown.first_published.is_empty() && unknown.last_published.is_empty());
        assert_eq!(listing_source(unknown), "Greenhouse");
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
