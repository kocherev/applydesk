#![forbid(unsafe_code)]

mod auth;
mod claude;
mod model;
mod profile_ui;
mod resume_import;

use model::discovery::{
    DiscoveryResults, LocationMatch, PAGE_SIZE, discover_starters, import_discovered,
    import_posting_url,
};
use model::{Desk, Job, Stage, open_job};
use rune::{
    AppSpec, Color, Cx, El, ScrollSpec, TextEdit, TextStyle, Tx, Waker, col, el, row, text,
    text_input,
};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const FONT_LICENSE: &str = include_str!("../assets/fonts/allo/OFL.txt");
const SIZE: (f32, f32) = (1160.0, 740.0);

// Rune paints in linear sRGB. Keep the authored palette in familiar hex sRGB.
const fn srgb_channel(byte: u32) -> f32 {
    let value = byte as f32 / 255.0;
    if value <= 0.04045 {
        return value / 12.92;
    }
    let adjusted = (value + 0.055) / 1.055;
    let square = adjusted * adjusted;
    // pow(adjusted, 2.4) = square * fifth_root(square).
    let mut root = 1.0;
    let mut i = 0;
    while i < 20 {
        let r2 = root * root;
        root = (4.0 * root + square / (r2 * r2)) / 5.0;
        i += 1;
    }
    square * root
}

const fn rgb(hex: u32) -> Color {
    Color {
        r: srgb_channel((hex >> 16) & 255),
        g: srgb_channel((hex >> 8) & 255),
        b: srgb_channel(hex & 255),
        a: 1.0,
    }
}

const BG: Color = rgb(0xf8f7f6);
const PANEL: Color = rgb(0xffffff);
const INSET: Color = rgb(0xf5f4f2);
const HOVER: Color = rgb(0xe6e5e2);
const STROKE: Color = rgb(0xdcdad7);
const INPUT_STROKE: Color = rgb(0x878c88);
const FOCUS: Color = rgb(0x303432);
const INK: Color = rgb(0x252725);
const SOFT: Color = rgb(0x535854);
const DIM: Color = rgb(0x666b67);
const DARK_INK: Color = Color::WHITE;
const MINT: Color = rgb(0x257151);
const ERROR: Color = rgb(0xa83835);
const BAR: f32 = 42.0;
const MATERIAL_FALLBACK: Color = rgb(0xe8e7e5);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Workspace,
    Board,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Packet,
    FollowUp,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrackerControl {
    Stage,
    Outcome,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Provider {
    #[default]
    ChatGpt,
    Claude,
}
impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::ChatGpt => "ChatGPT",
            Self::Claude => "Claude API",
        }
    }
    fn recipient(self) -> &'static str {
        match self {
            Self::ChatGpt => "OpenAI",
            Self::Claude => "Anthropic",
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum DraftIntent {
    #[default]
    Application,
    Resume,
    Fit,
}

enum TaskResult {
    Import(Result<Job, String>),
    Discovery(Result<DiscoveryResults, String>),
    Account(Result<Option<auth::Account>, String>),
    ClaudeAccount(Result<Option<claude::Account>, String>),
    ResumeImport(Result<String, String>),
    Draft(Result<String, String>),
}

struct State {
    desk: Desk,
    selected: Option<usize>,
    filter: Option<Stage>,
    screen: Screen,
    tab: Tab,
    onboarding: bool,
    demo: bool,
    add_open: bool,
    confirm_applied: bool,
    tracker_control: Option<TrackerControl>,
    manual: bool,
    discover: bool,
    keywords: TextEdit,
    discovery_location: TextEdit,
    discoveries: Option<DiscoveryResults>,
    search_query: Option<(String, String)>,
    pending_add: bool,
    disk_dirty: bool,
    discovery_offset: usize,
    profile_editor: Option<profile_ui::Editor>,
    account_open: bool,
    account_checked: bool,
    account: Option<auth::Account>,
    provider_tab: Provider,
    draft_provider: Provider,
    draft_intent: DraftIntent,
    fit_open: bool,
    fit_question: TextEdit,
    claude_account: Option<claude::Account>,
    claude_checked: bool,
    claude_key: TextEdit,
    draft_preview: Option<String>,
    draft_output: Option<String>,
    url: TextEdit,
    title: TextEdit,
    company: TextEdit,
    search: TextEdit,
    evidence: TextEdit,
    notes: TextEdit,
    follow_up: TextEdit,
    contacts: TextEdit,
    notice: String,
    error: bool,
    waker: Option<Waker>,
    pending: Option<Receiver<TaskResult>>,
}

impl State {
    fn from_desk(desk: Desk) -> Self {
        let mut s = Self {
            desk,
            selected: None,
            filter: None,
            screen: Screen::Workspace,
            tab: Tab::Overview,
            onboarding: false,
            demo: false,
            add_open: false,
            confirm_applied: false,
            tracker_control: None,
            manual: false,
            discover: false,
            keywords: TextEdit::new(""),
            discovery_location: TextEdit::new(""),
            discoveries: None,
            search_query: None,
            pending_add: false,
            disk_dirty: false,
            discovery_offset: 0,
            profile_editor: None,
            account_open: false,
            account_checked: false,
            account: None,
            provider_tab: Provider::ChatGpt,
            draft_provider: Provider::ChatGpt,
            draft_intent: DraftIntent::Application,
            fit_open: false,
            fit_question: TextEdit::new(""),
            claude_account: None,
            claude_checked: false,
            claude_key: TextEdit::new("").secure(),
            draft_preview: None,
            draft_output: None,
            url: TextEdit::new(""),
            title: TextEdit::new(""),
            company: TextEdit::new(""),
            search: TextEdit::new(""),
            evidence: TextEdit::new(""),
            notes: TextEdit::new(""),
            follow_up: TextEdit::new(""),
            contacts: TextEdit::new(""),
            notice: "Saved on this device".into(),
            error: false,
            waker: None,
            pending: None,
        };
        s.evidence = TextEdit::new(&s.desk.evidence);
        if !s.desk.jobs.is_empty() {
            s.select(0);
        }
        s
    }

    fn load() -> Self {
        match Desk::load() {
            Ok(desk) => {
                let mut s = Self::from_desk(desk);
                s.onboarding = s.desk.needs_onboarding();
                s
            }
            Err(err) => {
                let mut s = Self::from_desk(Desk::default());
                s.show_error(err);
                s
            }
        }
    }

    fn preview() -> Self {
        let mut s = Self::from_desk(Desk::demo());
        s.demo = true;
        s.notice = "Fictional roles • changes not saved".into();
        s
    }

    fn start_fresh(&mut self) {
        let keep = self.waker.clone();
        *self = Self::load();
        self.onboarding = false;
        self.waker = keep;
        if !self.error {
            self.desk.onboarded = true;
            self.save("Workspace ready on this Mac");
        }
    }

    fn start_demo(&mut self) {
        let keep = self.waker.clone();
        *self = Self::preview();
        self.waker = keep;
    }

    fn start_with_search(&mut self) {
        self.start_fresh();
        if !self.error {
            self.open_discovery();
        }
    }

    fn start_with_chatgpt(&mut self) {
        self.start_fresh();
        if !self.error {
            // Show the opt-in explanations; don't launch a browser or transmit data.
            self.show_account();
        }
    }

    fn show_error(&mut self, msg: impl Into<String>) {
        self.error = true;
        self.notice = msg.into();
    }

    fn select(&mut self, index: usize) {
        self.tracker_control = None;
        if let Some(j) = self.desk.jobs.get(index) {
            self.selected = Some(index);
            self.notes = TextEdit::new(&j.notes);
            self.follow_up = TextEdit::new(&j.follow_up);
            self.contacts = TextEdit::new(&j.contacts);
        } else {
            self.selected = None;
        }
    }

    fn save(&mut self, message: &str) {
        self.error = false;
        if self.demo {
            self.notice = "Fictional roles • changes not saved".into();
            return;
        }
        self.stage_note_edits();
        self.disk_dirty = true;
        match self.desk.save() {
            Ok(()) => {
                self.disk_dirty = false;
                self.notice = message.into();
            }
            Err(err) => self.show_error(err),
        }
    }

    fn set_stage(&mut self, stage: Stage) {
        let Some(i) = self.selected else {
            return;
        };
        if self.desk.jobs.get(i).is_some() {
            self.persist_changed();
            self.desk.set_stage(i, stage);
            if self.filter.is_some_and(|f| f != stage) {
                self.filter = None;
            }
            self.save(&format!("Moved to {}", stage.label()));
        }
    }

    fn toggle_tracker_control(&mut self, next: TrackerControl) {
        self.tracker_control = (self.tracker_control != Some(next)).then_some(next);
    }

    fn choose_stage(&mut self, stage: Stage) {
        self.tracker_control = None;
        if stage == Stage::Applied
            && self
                .selected
                .and_then(|i| self.desk.jobs.get(i))
                .is_some_and(|j| j.submitted_on.is_empty())
        {
            self.confirm_applied = true;
        } else {
            self.set_stage(stage);
        }
    }

    fn set_filter(&mut self, stage: Option<Stage>) {
        if !self.leave_tool_pane() {
            return;
        }
        self.persist_changed();
        self.filter = stage;
        self.screen = Screen::Workspace;
        if self
            .selected
            .and_then(|i| self.desk.jobs.get(i))
            .is_none_or(|j| stage.is_some_and(|f| f != j.stage))
        {
            if let Some(i) = self
                .desk
                .jobs
                .iter()
                .position(|j| stage.is_none_or(|f| f == j.stage))
            {
                self.select(i);
            } else {
                self.selected = None;
            }
        }
    }

    fn run_in_background(&mut self, status: &str, f: impl FnOnce() -> TaskResult + Send + 'static) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.error = false;
        self.notice = status.into();
        let wake = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            if let Some(wake) = wake {
                wake();
            }
        });
    }

    // Sidebar navigation should never silently discard an edit or abandon sign-in.
    fn in_tool_pane(&self) -> bool {
        self.add_open || self.profile_editor.is_some() || self.account_open || self.fit_open
    }

    fn leave_tool_pane(&mut self) -> bool {
        if self.pending.is_some() && !self.pending_add {
            return false;
        }
        if self
            .profile_editor
            .as_ref()
            .is_some_and(|editor| editor.profile() != self.desk.profile)
        {
            self.show_error("Save or cancel your profile changes first.");
            return false;
        }
        self.profile_editor = None;
        if self.add_open {
            self.cancel_add();
        }
        if self.account_open {
            self.close_account();
        }
        self.fit_open = false;
        self.tracker_control = None;
        true
    }

    fn open_add(&mut self) {
        if self.leave_tool_pane() {
            self.add_open = true;
            self.discover = false;
            self.manual = false;
            self.error = false;
        }
    }

    fn open_discovery(&mut self) {
        if !self.leave_tool_pane() {
            return;
        }
        self.add_open = true;
        self.discover = true;
        self.manual = false;
        self.error = false;
        if self.keywords.text.is_empty() {
            self.keywords = TextEdit::new(if self.desk.preferred_role.is_empty() {
                &self.desk.profile.target_role
            } else {
                &self.desk.preferred_role
            });
        }
        if self.discovery_location.text.is_empty() {
            self.discovery_location = TextEdit::new(if self.desk.preferred_location.is_empty() {
                &self.desk.profile.target_location
            } else {
                &self.desk.preferred_location
            });
        }
    }

    fn save_search_defaults(&mut self) {
        let (role, location) = self.current_search();
        if role.is_empty() || location.is_empty() || role.len() > 160 || location.len() > 160 {
            self.show_error("Enter a role and location of up to 160 bytes each.");
            return;
        }
        let old_role = std::mem::replace(&mut self.desk.preferred_role, role);
        let old_location = std::mem::replace(&mut self.desk.preferred_location, location);
        self.save("Search defaults saved on this Mac.");
        if self.error {
            self.desk.preferred_role = old_role;
            self.desk.preferred_location = old_location;
        }
    }

    fn current_search(&self) -> (String, String) {
        (
            self.keywords.text.trim().to_owned(),
            self.discovery_location.text.trim().to_owned(),
        )
    }

    fn search_is_current(&self) -> bool {
        self.search_query
            .as_ref()
            .is_some_and(|query| *query == self.current_search())
    }

    fn cancel_add(&mut self) {
        if self.pending_add {
            self.pending = None;
            self.pending_add = false;
        }
        self.add_open = false;
        self.error = false;
        self.discoveries = None;
        self.search_query = None;
        self.discovery_offset = 0;
        self.notice = if self.demo {
            "Fictional roles • changes not saved"
        } else {
            "Lookup cancelled"
        }
        .into();
    }

    fn begin_import(&mut self, url: String) {
        if self.pending.is_some() {
            return;
        }
        self.pending_add = true;
        self.run_in_background("Reading the employer’s public job board…", move || {
            TaskResult::Import(import_posting_url(&url))
        });
    }

    fn add(&mut self) {
        if self.pending.is_some() {
            return;
        }
        self.error = false;
        if self.discover {
            let (role, location) = self.current_search();
            if role.is_empty() || location.is_empty() || role.len() > 160 || location.len() > 160 {
                self.show_error("Enter a role and location of up to 160 bytes each.");
                return;
            }
            self.discoveries = None;
            self.search_query = Some((role.clone(), location.clone()));
            self.pending_add = true;
            self.discovery_offset = 0;
            self.run_in_background(
                "Checking the starter employers’ public boards…",
                move || TaskResult::Discovery(discover_starters(&role, &location)),
            );
        } else if self.manual {
            self.finish_import(Job::manual(
                &self.title.text,
                &self.company.text,
                &self.url.text,
            ));
        } else {
            let url = self.url.text.trim().to_owned();
            if url.is_empty() {
                self.show_error("Paste a Greenhouse or Ashby posting URL.");
                return;
            }
            self.begin_import(url);
        }
    }

    fn show_account(&mut self) {
        if self.account_open || !self.leave_tool_pane() {
            return;
        }
        self.account_open = true;
        self.switch_provider(Provider::ChatGpt);
    }

    fn close_account(&mut self) {
        self.claude_key.clear();
        self.account_open = false;
        self.error = false;
    }

    fn switch_provider(&mut self, provider: Provider) {
        if self.demo || self.pending.is_some() {
            return;
        }
        self.claude_key.clear();
        self.provider_tab = provider;
        self.error = false;
        match provider {
            Provider::ChatGpt if !self.account_checked => {
                self.run_in_background("Checking this Mac’s ChatGPT connection…", || {
                    TaskResult::Account(auth::current_account())
                });
            }
            Provider::Claude if !self.claude_checked => {
                self.run_in_background("Checking this Mac’s Claude connection…", || {
                    TaskResult::ClaudeAccount(claude::current_account())
                });
            }
            _ => {}
        }
    }

    fn connect(&mut self) {
        if self.demo || self.pending.is_some() {
            return;
        }
        let enable_usage = self.account.as_ref().is_some_and(|a| !a.plan_enabled);
        self.run_in_background("Finish signing in in your browser…", move || {
            TaskResult::Account(
                if enable_usage {
                    auth::enable_plan_usage()
                } else {
                    auth::start_sign_in()
                }
                .map(Some),
            )
        });
    }

    fn disconnect(&mut self) {
        self.run_in_background("Disconnecting ChatGPT from this Mac…", || {
            TaskResult::Account(auth::sign_out().map(|_| None))
        });
    }

    fn connect_claude(&mut self) {
        if self.demo || self.pending.is_some() {
            return;
        }
        let key = std::mem::replace(&mut self.claude_key, TextEdit::new("").secure());
        if key.text.trim().is_empty() {
            self.show_error("Paste a Claude Console API key.");
            return;
        }
        self.run_in_background("Verifying your API key with Anthropic…", move || {
            TaskResult::ClaudeAccount(claude::connect(key.text.trim()).map(Some))
        });
    }

    fn disconnect_claude(&mut self) {
        self.run_in_background("Removing the key from this Mac…", || {
            TaskResult::ClaudeAccount(claude::disconnect().map(|_| None))
        });
    }

    fn can_draft(&self, provider: Provider) -> bool {
        !self.demo
            && match provider {
                Provider::ChatGpt => self.account.as_ref().is_some_and(|a| a.plan_enabled),
                Provider::Claude => self.claude_account.is_some(),
            }
    }

    fn review_draft(&mut self, provider: Provider) {
        if !self.can_draft(provider) || self.pending.is_some() {
            return;
        }
        self.save_evidence();
        if self.error {
            return;
        }
        self.draft_provider = provider;
        self.draft_intent = DraftIntent::Application;
        self.draft_output = None;
        self.draft_preview = self.selected.and_then(|i| self.desk.packet(i));
    }

    fn open_fit(&mut self) {
        if !self.demo && self.pending.is_none() && self.selected.is_some() {
            self.fit_question = TextEdit::new("");
            self.fit_open = true;
        }
    }

    fn review_fit(&mut self, provider: Provider) {
        if !self.can_draft(provider) || self.pending.is_some() {
            return;
        }
        let Some(payload) = self
            .selected
            .and_then(|i| self.desk.role_review_prompt(i, &self.fit_question.text))
        else {
            self.show_error("Enter a question of up to 1,200 bytes.");
            return;
        };
        self.fit_open = false;
        self.error = false;
        self.draft_provider = provider;
        self.draft_intent = DraftIntent::Fit;
        self.draft_output = None;
        self.draft_preview = Some(payload);
    }

    fn send_draft(&mut self) {
        let provider = self.draft_provider;
        let intent = self.draft_intent;
        if !self.can_draft(provider) || self.pending.is_some() {
            return;
        }
        let Some(packet) = self.draft_preview.clone() else {
            return;
        };
        self.run_in_background(
            &format!("Drafting with {}…", provider.name()),
            move || {
                TaskResult::Draft(match (provider, intent) {
                    (Provider::ChatGpt, DraftIntent::Application) => auth::draft_packet(&packet),
                    (Provider::Claude, DraftIntent::Application) => claude::draft_packet(&packet),
                    (Provider::ChatGpt, DraftIntent::Resume) => auth::draft_resume(&packet),
                    (Provider::Claude, DraftIntent::Resume) => claude::draft_resume(&packet),
                    (Provider::ChatGpt, DraftIntent::Fit) => auth::review_fit(&packet),
                    (Provider::Claude, DraftIntent::Fit) => claude::review_fit(&packet),
                })
            },
        );
    }

    fn finish_import(&mut self, result: Result<Job, String>) {
        match result {
            Ok(mut job) => {
                if let (Some((role, location)), Some(results)) =
                    (&self.search_query, &self.discoveries)
                {
                    if results
                        .page(self.discovery_offset)
                        .iter()
                        .any(|hit| hit.job.id == job.id)
                    {
                        job.found_for_role = role.clone();
                        job.found_for_location = location.clone();
                        job.found_location_note =
                            if !model::discovery::listing_title_matches(&job, role) {
                                "The refreshed title no longer matches the search.".into()
                            } else {
                                match model::discovery::listing_location_match(&job, location) {
                                Some(LocationMatch::Matched) => {
                                    "Listing matches the location filter.".into()
                                }
                                Some(LocationMatch::Unknown) => {
                                    "Listing location is ambiguous. Verify eligibility.".into()
                                }
                                None => {
                                    "The refreshed listing no longer matches the location filter."
                                        .into()
                                }
                            }
                            };
                    }
                }
                self.persist_changed();
                let existing = self.desk.jobs.iter().any(|known| known.id == job.id);
                let index = self.desk.upsert(job);
                self.select(index);
                self.filter = None;
                self.search.clear();
                self.screen = Screen::Workspace;
                self.tab = Tab::Overview;
                self.add_open = false;
                self.url.clear();
                self.title.clear();
                self.company.clear();
                self.discoveries = None;
                self.discovery_offset = 0;
                self.search_query = None;
                self.save(if existing {
                    "Listing refreshed. Your notes and stage were kept."
                } else {
                    "Role added to your queue"
                });
            }
            Err(err) => self.show_error(err),
        }
    }

    fn notes_are_dirty(&self) -> bool {
        self.desk.evidence != self.evidence.text
            || self
                .selected
                .and_then(|i| self.desk.jobs.get(i))
                .is_some_and(|j| {
                    j.notes != self.notes.text
                        || j.contacts != self.contacts.text
                        || j.follow_up != self.follow_up.text
                })
    }

    fn stage_note_edits(&mut self) {
        self.desk.evidence.clone_from(&self.evidence.text);
        if let Some(j) = self.selected.and_then(|i| self.desk.jobs.get_mut(i)) {
            j.notes.clone_from(&self.notes.text);
            j.contacts.clone_from(&self.contacts.text);
            j.follow_up.clone_from(&self.follow_up.text);
        }
    }

    fn persist_changed(&mut self) {
        if self.disk_dirty || self.notes_are_dirty() {
            if self.demo {
                self.stage_note_edits();
            } else {
                self.save("Changes saved");
            }
        }
    }

    fn save_evidence(&mut self) {
        if self.demo {
            self.stage_note_edits();
        }
        self.save("Evidence saved");
    }

    fn save_follow_up(&mut self) {
        if self.demo {
            self.stage_note_edits();
        }
        self.save("Follow-up saved");
    }

    fn copy_packet(&mut self, tx: &mut Tx) {
        self.save_evidence();
        if self.error {
            return;
        }
        if let Some(packet) = self.selected.and_then(|i| self.desk.packet(i)) {
            tx.copy_then(packet, |s: &mut Self, result, _| match result {
                Ok(()) => s.notice = "Packet copied. Review it before sharing.".into(),
                Err(err) => s.show_error(format!("Could not copy packet: {err:?}")),
            });
        }
    }

    fn visit(&mut self, url: &str) {
        self.error = false;
        if let Err(err) = open_job(url) {
            self.show_error(err);
        }
    }
}

fn poll(s: &mut State, _: f64, _: &mut Tx) -> bool {
    if s.add_open && s.discover && s.search_query.is_some() && !s.search_is_current() {
        // Dropping the receiver abandons only the public lookup. Its late reply cannot add a role.
        if s.pending_add {
            s.pending = None;
            s.pending_add = false;
        }
        s.discoveries = None;
        s.search_query = None;
        s.discovery_offset = 0;
        s.error = false;
        s.notice = "Search criteria changed. Run a new search.".into();
        return true;
    }
    let Some(rx) = &s.pending else {
        return false;
    };
    let result = match rx.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => None,
    };
    s.pending = None;
    s.pending_add = false;
    match result {
        Some(TaskResult::Import(result)) => s.finish_import(result),
        Some(TaskResult::Discovery(Ok(jobs))) => {
            let count = jobs.len();
            let unavailable = jobs.source_errors.len();
            s.notice = if count == 0 {
                "No roles found on the boards checked. Try a broader title or add a posting manually.".into()
            } else {
                format!("{count} results. Verify location and requirements on the employer page.")
            };
            if unavailable > 0 {
                s.notice
                    .push_str(&format!(" {unavailable} board(s) could not be checked."));
            }
            s.discoveries = Some(jobs);
        }
        Some(TaskResult::Account(Ok(account))) => {
            s.account_checked = true;
            s.notice = if account.is_some() {
                "ChatGPT is connected on this Mac."
            } else {
                "No ChatGPT account connected."
            }
            .into();
            s.account = account;
        }
        Some(TaskResult::ClaudeAccount(Ok(account))) => {
            s.claude_checked = true;
            s.notice = if account.is_some() {
                "Claude API is connected on this Mac."
            } else {
                "No Claude API key connected."
            }
            .into();
            s.claude_account = account;
        }
        Some(TaskResult::ClaudeAccount(Err(err))) => s.show_error(err),
        Some(TaskResult::ResumeImport(Ok(text))) => {
            if let Some(editor) = &mut s.profile_editor {
                if editor.resume.text.trim().is_empty() {
                    editor.resume = TextEdit::new(&text);
                    s.notice = "Text imported. Review it before saving.".into();
                } else {
                    s.show_error("Kept your edited text. Clear it before importing a replacement.");
                }
            }
        }
        Some(TaskResult::ResumeImport(Err(err))) => {
            if s.profile_editor.is_some() {
                s.show_error(err);
            }
        }

        Some(TaskResult::Draft(Ok(draft))) => {
            s.draft_output = Some(draft);
            s.draft_preview = None;
            s.notice = "Draft ready. Check every claim before using it.".into();
        }
        Some(TaskResult::Account(Err(err))) => {
            if err.starts_with("Signed out locally.") {
                s.account = None;
            }
            s.show_error(err);
        }
        Some(TaskResult::Discovery(Err(err)) | TaskResult::Draft(Err(err))) => s.show_error(err),
        None => s.show_error("This task ended unexpectedly. Try again."),
    }
    true
}

fn label(value: impl Into<String>, size: f32, weight: f32, tone: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).lh(size + 5.0))
        .color(tone)
}

fn paragraph(value: impl Into<String>, size: f32, tone: Color) -> El {
    label(value, size, 430.0, tone).w_full().wrap()
}

fn spacer() -> El {
    el().grow(1.0)
}

fn rule() -> El {
    el().h(1.0).w_full().fill(STROKE.alpha(0.70))
}

fn stage_tone(stage: Stage) -> Color {
    match stage {
        Stage::Found => rgb(0x627589),
        Stage::Ready => rgb(0x796493),
        Stage::Applied => MINT,
        Stage::Interview => rgb(0x946d38),
        Stage::Archived => DIM,
    }
}

fn pill(value: impl Into<String>, tone: Color) -> El {
    row()
        .h(22.0)
        .gap(6.0)
        .center_y()
        .child(el().size(6.0, 6.0).radius(3.0).fill(tone))
        .child(label(value, 12.0, 480.0, tone))
}

// Original 20-point outline glyphs. Keep their stroke weight constant across chrome.
macro_rules! glyph {
    ($name:ident, $path:literal) => {
        static $name: rune::Icon = rune::Icon {
            name: stringify!($name), view: 20.0,
            body: concat!(r#"<path fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.45" d=""#, $path, r#""/>"#),
        };
    };
}
glyph!(FILE, "M5 2.5h6l4 4v11H5z M11 2.5v4.5h4 M7.5 10h5 M7.5 13h4");
glyph!(BOARD, "M3 4h14v12H3z M8 4v12 M12.5 4v12");
glyph!(FOLDER, "M2 6V4h6l2 2h8v10H2z");
glyph!(
    SEARCH,
    "M13 8.5a4.5 4.5 0 1 0-9 0 4.5 4.5 0 1 0 9 0 M12 12l4.5 4.5"
);
glyph!(ADD, "M10 4v12 M4 10h12");
glyph!(
    ACCOUNT,
    "M13.5 7a3.5 3.5 0 1 0-7 0 3.5 3.5 0 1 0 7 0 M3 17c.7-3.5 3.3-5 7-5s6.3 1.5 7 5"
);
glyph!(STACK, "M3 6l7-3 7 3-7 3z M3 10l7 3 7-3 M3 14l7 3 7-3");
glyph!(MAIL, "M2 4.5h16v11H2z M2.5 5l7.5 6 7.5-6");

fn icon(shape: &'static rune::Icon, size: f32, color: Color) -> El {
    rune::icon(shape, size).color(color)
}

fn button(
    key: impl Into<String>,
    title: impl Into<String>,
    strong: bool,
    action: impl Fn(&mut State) + 'static,
) -> El {
    button_tx(key, title, strong, move |s, _| action(s))
}

fn button_tx(
    key: impl Into<String>,
    title: impl Into<String>,
    strong: bool,
    action: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let title = title.into();
    row()
        .key(key.into())
        .role("button")
        .label(title.clone())
        .focusable(true)
        .hit()
        .h(33.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .fill(if strong { FOCUS } else { PANEL })
        .border(1.0, if strong { FOCUS } else { STROKE })
        .hover_fill(if strong { rgb(0x474b48) } else { INSET })
        .press_fill(if strong { rgb(0x1f2420) } else { HOVER })
        .on_press_tx(action)
        .child(label(
            title,
            12.0,
            630.0,
            if strong { DARK_INK } else { INK },
        ))
}

fn field(
    key: &'static str,
    title: &'static str,
    value: &TextEdit,
    placeholder: &'static str,
    edit: fn(&mut State) -> &mut TextEdit,
) -> El {
    let input = text_input(value, TextStyle::new(13.0, 440.0).lh(22.0))
        .key(key)
        .label(title)
        .w_full()
        .single_line()
        .color(INK)
        .placeholder(placeholder, DIM)
        .on_edit(edit);
    col()
        .gap(4.0)
        .w_full()
        .child(label(title, 11.0, 610.0, SOFT))
        .child(
            col()
                .h(36.0)
                .w_full()
                .padding(7.0)
                .radius(8.0)
                .fill(INSET)
                .border(1.0, INPUT_STROKE)
                .child(input),
        )
}

fn note_field(
    key: &'static str,
    title: &'static str,
    value: &TextEdit,
    placeholder: &'static str,
    edit: fn(&mut State) -> &mut TextEdit,
) -> El {
    col()
        .gap(4.0)
        .w_full()
        .child(label(title, 11.0, 610.0, SOFT))
        .child(
            col()
                .h(84.0)
                .w_full()
                .padding(8.0)
                .radius(8.0)
                .fill(INSET)
                .border(1.0, INPUT_STROKE)
                .child(
                    text_input(value, TextStyle::new(13.0, 440.0).lh(21.0))
                        .key(key)
                        .label(title)
                        .w_full()
                        .h_full()
                        .color(INK)
                        .placeholder(placeholder, DIM)
                        .on_edit(edit),
                ),
        )
}

fn active_choice(
    key: impl Into<String>,
    title: &str,
    active: bool,
    action: impl Fn(&mut State) + 'static,
) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(title)
        .focusable(true)
        .hit()
        .h(29.0)
        .px(9.0)
        .center_y()
        .radius(6.0)
        .fill(if active { HOVER } else { Color::TRANSPARENT })
        .hover_fill(HOVER)
        .on_press(action)
        .child(label(
            title,
            12.0,
            if active { 590.0 } else { 465.0 },
            if active { INK } else { SOFT },
        ))
}

fn side_action(
    key: &str,
    title: &str,
    symbol: &'static rune::Icon,
    active: bool,
    action: impl Fn(&mut State) + 'static,
) -> El {
    row()
        .key(key.to_owned())
        .role("button")
        .label(title)
        .focusable(true)
        .hit()
        .w_full()
        .h(31.0)
        .px(8.0)
        .gap(9.0)
        .center_y()
        .radius(6.0)
        .fill(if active { HOVER } else { Color::TRANSPARENT })
        .hover_fill(HOVER)
        .on_press(action)
        .child(icon(symbol, 16.0, SOFT))
        .child(
            label(title, 13.0, 520.0, INK)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
}

fn matches(s: &State, j: &Job) -> bool {
    if s.screen == Screen::Workspace && s.filter.is_some_and(|stage| stage != j.stage) {
        return false;
    }
    let query = s.search.text.trim();
    if query.is_empty() {
        return true;
    }
    let searchable = format!(
        "{} {} {} {}",
        j.title, j.company, j.location, j.workplace_type
    )
    .to_lowercase();
    query
        .split_whitespace()
        .all(|word| searchable.contains(&word.to_lowercase()))
}

fn rail(s: &State, width: f32, inset: f32) -> El {
    let mut groups = col()
        .w_full()
        .gap(6.0)
        .child(label("SAVED ROLES", 9.5, 640.0, DIM).px(8.0).py(3.0));
    let mut visible = 0;
    for stage in Stage::ALL {
        let count = s.desk.jobs.iter().filter(|j| j.stage == stage).count();
        let current = s.screen == Screen::Workspace && s.filter == Some(stage);
        let mut group = col().w_full().gap(2.0).child(
            row()
                .key(format!("filter-{}", stage.label()))
                .role("button")
                .label(format!("Filter {}, {count} roles", stage.label()))
                .focusable(true)
                .hit()
                .w_full()
                .h(28.0)
                .px(8.0)
                .gap(7.0)
                .center_y()
                .radius(6.0)
                .fill(if current { HOVER } else { Color::TRANSPARENT })
                .hover_fill(HOVER)
                .on_press(move |s: &mut State| s.set_filter((!current).then_some(stage)))
                .child(el().size(6.0, 6.0).radius(3.0).fill(stage_tone(stage)))
                .child(label(
                    stage.label(),
                    11.5,
                    560.0,
                    if current { INK } else { DIM },
                ))
                .child(spacer())
                .child(label(count.to_string(), 11.0, 450.0, DIM)),
        );
        if s.screen == Screen::Board || s.filter.is_none_or(|f| f == stage) {
            for (i, j) in s
                .desk
                .jobs
                .iter()
                .enumerate()
                .filter(|(_, j)| j.stage == stage && matches(s, j))
            {
                visible += 1;
                let on = s.screen == Screen::Workspace && s.selected == Some(i);
                group = group.child(
                    row()
                        .key(format!("job-{i}"))
                        .role("button")
                        .label(format!("{} at {}", j.title, j.company))
                        .focusable(true)
                        .hit()
                        .w_full()
                        .h(38.0)
                        .pl(13.0)
                        .pr(6.0)
                        .gap(8.0)
                        .center_y()
                        .radius(6.0)
                        .fill(if on {
                            rgb(0xdedfdc)
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover_fill(HOVER)
                        .on_press(move |s: &mut State| {
                            if !s.leave_tool_pane() {
                                return;
                            }
                            s.persist_changed();
                            if s.screen == Screen::Board {
                                s.filter = None;
                            }
                            s.select(i);
                            s.tab = Tab::Overview;
                            s.screen = Screen::Workspace;
                        })
                        .child(icon(&FILE, 15.0, if on { INK } else { DIM }))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(
                                    label(&j.title, 12.5, if on { 590.0 } else { 480.0 }, INK)
                                        .w_full()
                                        .truncate(),
                                )
                                .child(label(&j.company, 11.0, 440.0, DIM).w_full().truncate()),
                        ),
                );
            }
        }
        groups = groups.child(group);
    }
    if visible == 0 {
        let empty = if !s.search.text.trim().is_empty() {
            "No matching roles."
        } else if s.desk.jobs.is_empty() {
            "Add a role to start your list."
        } else {
            "No roles in this stage."
        };
        groups = groups.child(paragraph(empty, 11.5, SOFT).px(8.0).py(6.0));
    }
    col()
        .w(width)
        .h_full()
        .fill(MATERIAL_FALLBACK)
        .system_material(rune::SystemMaterial::Sidebar)
        .child(
            row()
                .w_full()
                .h(BAR)
                .pl(inset + 10.0)
                .gap(7.0)
                .center_y()
                .window_drag()
                .child(icon(&STACK, 15.0, SOFT))
                .child(label("ApplyDesk", 12.5, 590.0, INK)),
        )
        .child(
            col()
                .w_full()
                .px(9.0)
                .gap(2.0)
                .child(side_action(
                    "add-role",
                    "Add role",
                    &ADD,
                    s.add_open,
                    State::open_add,
                ))
                .child(side_action(
                    "view-board",
                    "Application board",
                    &BOARD,
                    !s.in_tool_pane() && s.screen == Screen::Board,
                    |s| {
                        if !s.leave_tool_pane() {
                            return;
                        }
                        s.persist_changed();
                        s.screen = Screen::Board;
                    },
                ))
                .child(side_action(
                    "view-queue",
                    "All roles",
                    &FOLDER,
                    !s.in_tool_pane() && s.screen == Screen::Workspace && s.filter.is_none(),
                    |s| s.set_filter(None),
                )),
        )
        .child(
            col().w_full().px(10.0).py(9.0).child(
                row()
                    .h(30.0)
                    .w_full()
                    .px(7.0)
                    .gap(6.0)
                    .center_y()
                    .radius(6.0)
                    .fill(PANEL.alpha(0.63))
                    .border(1.0, STROKE)
                    .child(icon(&SEARCH, 14.0, DIM))
                    .child(
                        text_input(&s.search, TextStyle::new(12.0, 440.0))
                            .key("search")
                            .label("Search saved roles")
                            .single_line()
                            .grow(1.0)
                            .min_w(0.0)
                            .color(INK)
                            .placeholder("Search roles", DIM)
                            .on_edit(|s: &mut State| &mut s.search),
                    )
                    .child(if s.search.text.is_empty() {
                        label("⌘F", 10.0, 480.0, DIM)
                    } else {
                        row()
                            .key("clear-rail-search")
                            .role("button")
                            .label("Clear saved role search")
                            .focusable(true)
                            .hit()
                            .size(24.0, 24.0)
                            .center()
                            .radius(5.0)
                            .hover_fill(HOVER)
                            .on_press(|s: &mut State| s.search.clear())
                            .child(label("×", 14.0, 500.0, DIM))
                    }),
            ),
        )
        .child(
            groups
                .px(8.0)
                .scroll(ScrollSpec::default())
                .grow(1.0)
                .min_h(0.0),
        )
        .child(
            col()
                .w_full()
                .px(9.0)
                .py(10.0)
                .gap(2.0)
                .child(side_action(
                    "profile",
                    "Work profile",
                    &FILE,
                    s.profile_editor.is_some(),
                    State::open_profile,
                ))
                .child(side_action(
                    "account",
                    "Provider accounts",
                    &ACCOUNT,
                    s.account_open,
                    State::show_account,
                ))
                .children(s.demo.then(|| {
                    side_action("exit-demo", "Leave demo", &FOLDER, false, |s| {
                        if s.leave_tool_pane() {
                            s.start_fresh();
                        }
                    })
                })),
        )
}

fn date_value(v: &str) -> String {
    if v.is_empty() {
        "Not provided".into()
    } else {
        v.get(..10)
            .filter(|s| s.as_bytes().iter().filter(|&&c| c == b'-').count() == 2)
            .unwrap_or(v)
            .to_owned()
    }
}

fn overview(j: &Job, demo: bool) -> El {
    let source = if demo {
        "Fictional example"
    } else {
        model::discovery::listing_source(j)
    };
    let fit_summary = (!j.found_for_role.is_empty()).then(|| {
        format!(
            "Matched “{}” in “{}”. {}",
            j.found_for_role, j.found_for_location, j.found_location_note
        )
    });
    let mut fields = col().w_full();
    for (i, question) in j.questions.iter().enumerate() {
        fields = fields
            .child(
                row()
                    .key(format!("question-{i}"))
                    .w_full()
                    .min_h(36.0)
                    .py(6.0)
                    .gap(10.0)
                    .center_y()
                    .child(icon(&FILE, 14.0, DIM))
                    .child(paragraph(&question.label, 13.0, INK).grow(1.0).min_w(0.0))
                    .child(label(
                        if question.required {
                            "Required"
                        } else {
                            "Optional"
                        },
                        11.5,
                        450.0,
                        DIM,
                    )),
            )
            .child(rule());
    }
    if j.questions.is_empty() {
        fields = fields.child(paragraph("Form fields not verified.", 13.0, SOFT));
    }
    let mut dates = row().w_full().gap(14.0).flex_wrap();
    for (title, value) in [
        ("First published", &j.first_published),
        ("Last published", &j.last_published),
        ("Updated", &j.updated_at),
        ("First seen", &j.first_seen),
    ] {
        if value.is_empty() {
            continue;
        }
        dates = dates.child(
            col()
                .gap(3.0)
                .grow(1.0)
                .min_w(106.0)
                .child(label(title, 11.5, 480.0, DIM))
                .child(label(date_value(value), 13.0, 525.0, INK)),
        );
    }
    col()
        .gap(20.0)
        .w_full()
        .child(
            col()
                .w_full()
                .padding(12.0)
                .gap(7.0)
                .radius(10.0)
                .fill(INSET)
                .border(1.0, STROKE)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .flex_wrap()
                        .center_y()
                        .child(label(
                            if fit_summary.is_some() {
                                "Source and fit"
                            } else {
                                "Source"
                            },
                            14.0,
                            620.0,
                            INK,
                        ))
                        .child(spacer())
                        .child(pill(source, SOFT)),
                )
                .children(fit_summary.map(|fit| paragraph(fit, 13.0, INK)))
                .children((!demo).then(|| {
                    row().w_full().child(button(
                        "ask-fit",
                        "Ask about this role",
                        false,
                        State::open_fit,
                    ))
                })),
        )
        .child(
            col()
                .w_full()
                .gap(7.0)
                .child(label("Posting dates", 14.0, 610.0, INK))
                .child(dates),
        )
        .children((!j.description.is_empty()).then(|| {
            col()
                .w_full()
                .gap(5.0)
                .child(label("Employer posting excerpt", 15.0, 630.0, INK))
                .child(paragraph(
                    j.description.chars().take(1_700).collect::<String>(),
                    12.5,
                    SOFT,
                ))
        }))
        .child(label("Form fields", 15.0, 620.0, INK))
        .child(fields)
}

fn packet(s: &State) -> El {
    let chatgpt = s.can_draft(Provider::ChatGpt);
    let claude = s.can_draft(Provider::Claude);
    col()
        .gap(12.0)
        .w_full()
        .child(note_field(
            "evidence",
            "Work examples · shared",
            &s.evidence,
            "What you built and what changed",
            |s| &mut s.evidence,
        ))
        .child(note_field(
            "role-notes",
            "Role notes",
            &s.notes,
            "Draft answers or notes",
            |s| &mut s.notes,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(button_tx(
                    "copy-packet",
                    if s.demo {
                        "Copy packet"
                    } else {
                        "Save & copy packet"
                    },
                    true,
                    State::copy_packet,
                ))
                .child(button(
                    "save-evidence",
                    if s.demo {
                        "Keep notes in demo"
                    } else {
                        "Save notes"
                    },
                    false,
                    State::save_evidence,
                ))
                .child(button(
                    "packet-profile",
                    "Edit profile",
                    false,
                    State::open_profile,
                )),
        )
        .children((!s.demo).then(|| rule()))
        .children((!s.demo).then(|| {
            col().gap(6.0).w_full().child(
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .children(chatgpt.then(|| {
                        button("review-draft", "Review for ChatGPT", false, |s| {
                            s.review_draft(Provider::ChatGpt)
                        })
                    }))
                    .children(claude.then(|| {
                        button("review-claude", "Review for Claude", false, |s| {
                            s.review_draft(Provider::Claude)
                        })
                    }))
                    .children((!s.demo && !chatgpt && !claude).then(|| {
                        button(
                            "packet-providers",
                            "Connect a provider",
                            false,
                            State::show_account,
                        )
                    })),
            )
        }))
}

fn followup(s: &State) -> El {
    let draft = s.selected.and_then(|i| s.desk.follow_up_draft(i));
    col()
        .gap(12.0)
        .w_full()
        .child(note_field(
            "contacts",
            "Who to contact",
            &s.contacts,
            "Name and contact details",
            |s| &mut s.contacts,
        ))
        .child(note_field(
            "follow-up",
            "Next step",
            &s.follow_up,
            "When and what to send",
            |s| &mut s.follow_up,
        ))
        .child(
            row()
                .gap(8.0)
                .flex_wrap()
                .child(button(
                    "save-followup",
                    if s.demo {
                        "Keep notes in demo"
                    } else {
                        "Save follow-up"
                    },
                    true,
                    State::save_follow_up,
                ))
                .children(draft.map(|draft| {
                    button_tx("copy-follow-up", "Copy draft", false, move |_, tx| {
                        tx.copy_then(draft.clone(), |s: &mut State, result, _| match result {
                            Ok(()) => {
                                s.notice = "Follow-up draft copied. Nothing was sent.".into();
                                s.error = false;
                            }
                            Err(err) => s.show_error(format!("Could not copy draft: {err:?}")),
                        });
                    })
                })),
        )
}

fn status_bar(s: &State) -> El {
    let dirty = s.notes_are_dirty() || s.disk_dirty;
    let (persistence, tone) = if s.demo {
        ("Demo · not saved", DIM)
    } else if dirty {
        ("Unsaved changes", SOFT)
    } else {
        ("Saved on this device", MINT)
    };
    let notice = s.notice.as_str();
    let show_notice = !notice.is_empty()
        && notice != "Saved on this device"
        && notice != "Fictional roles • changes not saved"
        && (!dirty || s.error || notice.contains("copied"));
    row()
        .h(28.0)
        .w_full()
        .px(16.0)
        .gap(12.0)
        .center_y()
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(el().size(5.0, 5.0).radius(2.5).fill(tone))
                .child(label(persistence, 11.0, 530.0, tone)),
        )
        .children(show_notice.then(|| {
            label(notice, 11.0, 440.0, if s.error { ERROR } else { DIM })
                .grow(1.0)
                .min_w(0.0)
                .truncate()
        }))
}

fn inspector(s: &State, width: f32) -> El {
    let job = s
        .selected
        .and_then(|i| s.desk.jobs.get(i))
        .filter(|j| matches(s, j));
    let Some(j) = job else {
        let empty = s.desk.jobs.is_empty();
        return col().grow(1.0).min_h(0.0).w_full().center().child(
            col()
                .w(width.min(390.0))
                .gap(12.0)
                .child(icon(&FOLDER, 30.0, DIM))
                .child(label(
                    if empty {
                        "Add your first role"
                    } else if s.search.text.trim().is_empty() {
                        "No role selected"
                    } else {
                        "No role open"
                    },
                    24.0,
                    590.0,
                    INK,
                ))
                .children(empty.then(|| {
                    row()
                        .gap(8.0)
                        .flex_wrap()
                        .child(button(
                            "empty-find",
                            "Find roles",
                            true,
                            State::open_discovery,
                        ))
                        .child(button("empty-add", "Add role", false, |s| {
                            s.add_open = true
                        }))
                        .child(button(
                            "empty-profile",
                            "Add your résumé",
                            false,
                            State::open_profile,
                        ))
                })),
        );
    };
    let mut stage_choices = row().gap(4.0).flex_wrap();
    if s.tracker_control == Some(TrackerControl::Stage) {
        for stage in Stage::ALL {
            stage_choices = stage_choices.child(active_choice(
                format!("stage-{}", stage.label()),
                stage.label(),
                j.stage == stage,
                move |s| s.choose_stage(stage),
            ));
        }
    }
    let controls = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .child(button(
            "edit-stage",
            format!("Stage: {} ▾", j.stage.label()),
            false,
            |s| {
                s.toggle_tracker_control(TrackerControl::Stage);
            },
        ))
        .child(button(
            "edit-outcome",
            format!("Outcome: {} ▾", j.outcome.label()),
            false,
            |s| {
                s.toggle_tracker_control(TrackerControl::Outcome);
            },
        ));
    let mut tabs = row().gap(4.0).flex_wrap();
    for (tab, title) in [
        (Tab::Overview, "Overview"),
        (Tab::Packet, "Packet"),
        (Tab::FollowUp, "Follow-up"),
    ] {
        tabs = tabs.child(active_choice(
            format!("tab-{title}"),
            title,
            s.tab == tab,
            move |s| {
                s.tab = tab;
                s.tracker_control = None;
            },
        ));
    }
    let body = match s.tab {
        Tab::Overview => overview(j, s.demo),
        Tab::Packet => packet(s),
        Tab::FollowUp => followup(s),
    };
    let mut meta = row()
        .gap(7.0)
        .center_y()
        .flex_wrap()
        .child(label(&j.company, 14.0, 580.0, INK));
    if !j.location.is_empty() {
        meta = meta
            .child(label("·", 13.0, 500.0, DIM))
            .child(label(&j.location, 13.0, 450.0, SOFT).wrap());
    }
    let url = j.url.clone();
    let apply_url = j.apply_url.clone();
    let document = col()
        .w(width)
        .gap(12.0)
        .py(18.0)
        .child(
            col()
                .w_full()
                .gap(7.0)
                .child(label(&j.title, 28.0, 590.0, INK).w_full().wrap())
                .child(meta),
        )
        .children((!s.demo).then(|| {
            row()
                .gap(8.0)
                .flex_wrap()
                .child(button(
                    "official",
                    "Employer posting ↗",
                    false,
                    move |s| s.visit(&url),
                ))
                .children((!apply_url.is_empty()).then(|| {
                    button(
                        "application-form",
                        "Application form ↗",
                        false,
                        move |s| s.visit(&apply_url),
                    )
                }))
        }))
        .child(controls)
        .children((s.tracker_control == Some(TrackerControl::Stage)).then_some(stage_choices))
        .children(
            (s.tracker_control == Some(TrackerControl::Outcome)).then(|| profile_ui::outcomes(j)),
        )
        .children(
            (!j.submitted_on.is_empty())
                .then(|| label(format!("Submitted {}", j.submitted_on), 12.0, 500.0, MINT)),
        )
        .child(rule())
        .child(tabs)
        .child(body);
    col().grow(1.0).min_h(0.0).w_full().items_center().child(
        col()
            .w_full()
            .items_center()
            .child(document)
            .scroll(ScrollSpec::default())
            .grow(1.0)
            .min_h(0.0),
    )
}

fn board(s: &State, width: f32) -> El {
    // Five stage labels and cards need at least 132 pt per lane.
    let compact = width < 740.0;
    let mut columns = if compact {
        col().w_full().gap(13.0)
    } else {
        row().w_full().gap(10.0).grow(1.0).min_h(0.0)
    };
    for stage in Stage::ALL {
        let mut cards = col().w_full().gap(6.0);
        let mut count = 0;
        for (i, j) in s
            .desk
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| j.stage == stage && matches(s, j))
        {
            count += 1;
            cards = cards.child(
                col()
                    .key(format!("board-job-{i}"))
                    .role("button")
                    .label(format!("Open {} at {}", j.title, j.company))
                    .focusable(true)
                    .hit()
                    .w_full()
                    .padding(10.0)
                    .gap(4.0)
                    .radius(7.0)
                    .continuous_corners()
                    .fill(PANEL)
                    .border(1.0, STROKE)
                    .hover_fill(INSET)
                    .on_press(move |s: &mut State| {
                        s.persist_changed();
                        s.filter = None;
                        s.select(i);
                        s.tab = Tab::Overview;
                        s.screen = Screen::Workspace;
                    })
                    .child(label(&j.title, 13.0, 585.0, INK).w_full().wrap())
                    .child(label(&j.company, 11.5, 475.0, DIM).w_full().wrap())
                    .children(profile_ui::outcome_badge(j))
                    .children(
                        (!j.follow_up.is_empty() && j.outcome == model::Outcome::None).then(|| {
                            row()
                                .gap(5.0)
                                .center_y()
                                .child(icon(&MAIL, 12.0, MINT))
                                .child(label("Follow-up", 11.0, 480.0, MINT))
                        }),
                    ),
            );
        }
        if count == 0 {
            cards = cards.child(
                paragraph(
                    if s.search.text.trim().is_empty() {
                        "No roles"
                    } else {
                        "No matches"
                    },
                    11.5,
                    DIM,
                )
                .px(4.0)
                .py(2.0),
            );
        }
        let lane = col()
            .gap(8.0)
            .min_w(0.0)
            .padding(8.0)
            .radius(10.0)
            .continuous_corners()
            .fill(INSET)
            .border(1.0, STROKE)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(pill(stage.label(), stage_tone(stage)))
                    .child(spacer())
                    .child(label(count.to_string(), 12.0, 475.0, DIM)),
            );
        columns = columns.child(if compact {
            lane.w_full().child(cards)
        } else {
            lane.grow(1.0)
                .h_full()
                .child(cards.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
        });
    }
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(18.0)
        .gap(14.0)
        .children(
            (!s.search.text.trim().is_empty()).then(|| label("Search results", 13.0, 590.0, SOFT)),
        )
        .child(if compact {
            columns.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0)
        } else {
            columns
        })
}

fn onboarding(width: f32, inset: f32) -> El {
    let lane = |stage: Stage, title: &str, company: &str, glyph: &str, tint: Color| {
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(8.0)
            .child(pill(stage.label(), stage_tone(stage)))
            .child(
                col()
                    .w_full()
                    .min_h(104.0)
                    .gap(6.0)
                    .padding(9.0)
                    .radius(9.0)
                    .continuous_corners()
                    .border(1.0, STROKE.alpha(0.75))
                    .fill(PANEL.alpha(0.94))
                    .child(
                        row()
                            .size(21.0, 21.0)
                            .center()
                            .radius(6.0)
                            .fill(tint.alpha(0.11))
                            .child(label(glyph, 11.0, 650.0, tint)),
                    )
                    .child(label(title, 12.0, 610.0, INK).w_full().wrap())
                    .child(paragraph(company, 11.0, SOFT)),
            )
    };
    let preview = col()
        .grow(1.0)
        .min_w(0.0)
        .radius(16.0)
        .continuous_corners()
        .fill(PANEL.alpha(0.71))
        .border(1.0, Color::WHITE.alpha(0.90))
        .shadow(8.0, 28.0, Color::BLACK.alpha(0.09))
        .child(
            row()
                .w_full()
                .h(43.0)
                .px(14.0)
                .gap(7.0)
                .center_y()
                .child(icon(&BOARD, 15.0, SOFT))
                .child(label("Application board", 12.0, 610.0, INK))
                .child(spacer())
                .child(label("Sample", 11.0, 480.0, SOFT)),
        )
        .child(rule())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .padding(12.0)
                .fill(INSET.alpha(0.55))
                .child(lane(
                    Stage::Found,
                    "Product Engineer",
                    "Northstar",
                    "N",
                    rgb(0x526880),
                ))
                .child(lane(
                    Stage::Ready,
                    "UX Engineer",
                    "Fieldwork",
                    "F",
                    rgb(0x795b83),
                ))
                .child(lane(
                    Stage::Applied,
                    "Design Engineer",
                    "Forma Studio",
                    "F",
                    MINT,
                )),
        )
        .child(rule())
        .child(
            row()
                .w_full()
                .h(45.0)
                .px(14.0)
                .gap(8.0)
                .center_y()
                .child(icon(&MAIL, 15.0, SOFT))
                .child(label("Follow up", 12.0, 600.0, INK))
                .child(spacer())
                .child(label("Forma Studio · Dec 14", 11.0, 470.0, SOFT)),
        );

    let intro = col()
        .w(if width < 840.0 { 280.0 } else { 322.0 })
        .gap(15.0)
        .child(label("Your job search", 32.0, 650.0, INK).w_full().wrap())
        .child(paragraph(
            "Find roles, tailor your application, and track replies.",
            15.0,
            SOFT,
        ))
        .child(
            row()
                .gap(8.0)
                .child(button_tx("start-find", "Find roles", true, |s, tx| {
                    s.start_with_search();
                    if s.add_open {
                        tx.focus("keywords", true);
                    }
                }))
                .child(button("open-demo", "Try demo", false, State::start_demo)),
        )
        .child(
            row()
                .gap(3.0)
                .flex_wrap()
                .child(
                    button("start-fresh", "Open workspace", false, State::start_fresh)
                        .fill(Color::TRANSPARENT)
                        .border(1.0, Color::TRANSPARENT),
                )
                .child(
                    button(
                        "start-chatgpt",
                        "Connect ChatGPT",
                        false,
                        State::start_with_chatgpt,
                    )
                    .fill(Color::TRANSPARENT)
                    .border(1.0, Color::TRANSPARENT),
                ),
        )
        .child(label("No account needed", 11.0, 470.0, SOFT));

    col()
        .w_full()
        .h_full()
        .fill(MATERIAL_FALLBACK)
        .system_material(rune::SystemMaterial::Glass)
        .child(
            row()
                .w_full()
                .h(BAR)
                .pl(inset + 10.0)
                .gap(7.0)
                .center_y()
                .window_drag()
                .child(icon(&STACK, 15.0, SOFT))
                .child(label("ApplyDesk", 12.5, 590.0, INK)),
        )
        .child(
            col().w_full().grow(1.0).min_h(0.0).center().child(
                row()
                    .w((width - 56.0).min(918.0))
                    .gap(if width < 840.0 { 22.0 } else { 48.0 })
                    .center_y()
                    .child(intro)
                    .child(preview),
            ),
        )
}

fn scrim(key: &'static str, card: El) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.20))
        .center()
        .child(card)
}

fn modal(key: &'static str, w: f32, escape: impl Fn(&mut State) + 'static) -> El {
    col()
        .key(key)
        .modal(true, escape)
        .w(w)
        .padding(20.0)
        .gap(12.0)
        .radius(13.0)
        .fill(PANEL)
        .border(1.0, STROKE)
        .shadow(12.0, 36.0, Color::BLACK.alpha(0.13))
}

fn dialog(s: &State, _height: f32) -> El {
    let title = if s.discover {
        "Find roles"
    } else if s.manual {
        "Add a role manually"
    } else {
        "Import a posting"
    };
    let modes = row()
        .gap(4.0)
        .padding(3.0)
        .radius(8.0)
        .fill(INSET)
        .flex_wrap()
        .child(active_choice(
            "import-mode",
            "Posting link",
            !s.manual && !s.discover,
            |s| {
                if s.pending.is_none() {
                    s.manual = false;
                    s.discover = false;
                    s.error = false;
                }
            },
        ))
        .child(active_choice(
            "discover-mode",
            "Find roles",
            s.discover,
            State::open_discovery,
        ))
        .child(active_choice("manual-mode", "Manual", s.manual, |s| {
            if s.pending.is_none() {
                s.manual = true;
                s.discover = false;
                s.error = false;
            }
        }));
    let mut body = col().w_full().gap(12.0).children((!s.discover).then(|| {
        field(
            "role-url",
            "Employer URL",
            &s.url,
            if s.manual {
                "https://company.example/careers/role"
            } else {
                "Greenhouse or Ashby job URL"
            },
            |s| &mut s.url,
        )
    }));
    let mut pagination = None;
    if s.manual {
        body = body
            .child(field(
                "manual-company",
                "Company",
                &s.company,
                "Company name",
                |s| &mut s.company,
            ))
            .child(field(
                "manual-title",
                "Role title",
                &s.title,
                "Role title",
                |s| &mut s.title,
            ));
    }
    let action = if s.pending.is_some() {
        "Reading…"
    } else if s.manual {
        "Save role"
    } else if s.discover {
        "Find roles"
    } else {
        "Import role"
    };
    let submit = || button("confirm-add", action, true, State::add).disabled(s.pending.is_some());
    if s.discover {
        body = body
            .child(
                row()
                    .gap(8.0)
                    .w_full()
                    .child(col().grow(1.0).min_w(0.0).child(field(
                        "keywords",
                        "Role",
                        &s.keywords,
                        "e.g. Product Designer",
                        |s| &mut s.keywords,
                    )))
                    .child(col().grow(1.0).min_w(0.0).child(field(
                        "discovery-location",
                        "Location",
                        &s.discovery_location,
                        "e.g. New York or Remote",
                        |s| &mut s.discovery_location,
                    ))),
            )
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .flex_wrap()
                    .child(submit())
                    .children((!s.demo).then(|| {
                        button(
                            "save-search-defaults",
                            "Save defaults",
                            false,
                            State::save_search_defaults,
                        )
                        .disabled(s.pending.is_some())
                    }))
                    .children(
                        (s.notice == "Search defaults saved on this Mac.")
                            .then(|| label("Saved on this Mac", 11.0, 500.0, MINT)),
                    ),
            );
        if let Some(results) = s
            .discoveries
            .as_ref()
            .filter(|r| s.search_is_current() && r.len() > 0)
        {
            let page = results.page(s.discovery_offset);
            let mut list = col()
                .gap(4.0)
                .w_full()
                .key(format!("discovery-page-{}", s.discovery_offset));
            for (i, hit) in page.iter().enumerate() {
                let job = &hit.job;
                let id = job.id.clone();
                let url = job.url.clone();
                let location = if job.location.is_empty() {
                    "Location not listed"
                } else {
                    &job.location
                };
                let match_note = if hit.location_match == LocationMatch::Unknown {
                    " · Verify location"
                } else {
                    ""
                };
                list = list.child(
                    row()
                        .w_full()
                        .px(8.0)
                        .py(5.0)
                        .gap(6.0)
                        .center_y()
                        .radius(7.0)
                        .fill(INSET)
                        .border(1.0, STROKE)
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(2.0)
                                .child(label(&job.title, 12.0, 630.0, INK).w_full().wrap())
                                .child(paragraph(
                                    format!("{} · {location}{match_note}", job.company),
                                    11.0,
                                    DIM,
                                )),
                        )
                        .child(
                            button(format!("evidence-{i}"), "Posting ↗", false, move |s| {
                                s.visit(&url)
                            })
                            .label(format!("Open posting for {} at {}", job.title, job.company)),
                        )
                        .child(
                            button(format!("discovery-{i}"), "Add", false, move |s| {
                                if !s.search_is_current() || s.pending.is_some() {
                                    return;
                                }
                                let id = id.clone();
                                s.pending_add = true;
                                s.run_in_background(
                                    "Checking this role is still listed…",
                                    move || TaskResult::Import(import_discovered(&id)),
                                );
                            })
                            .label(format!("Add {} at {}", job.title, job.company))
                            .disabled(s.pending.is_some()),
                        ),
                );
            }
            body = body.child(list);
            if results.len() > PAGE_SIZE {
                pagination = Some(
                    row()
                        .center_y()
                        .gap(8.0)
                        .children((s.discovery_offset > 0).then(|| {
                            button("discovery-previous", "Previous", false, |s| {
                                s.discovery_offset = s.discovery_offset.saturating_sub(PAGE_SIZE);
                            })
                        }))
                        .child(label(
                            format!(
                                "{}–{} of {}",
                                s.discovery_offset + 1,
                                s.discovery_offset + page.len(),
                                results.len()
                            ),
                            12.0,
                            500.0,
                            DIM,
                        ))
                        .children((s.discovery_offset + page.len() < results.len()).then(|| {
                            button("discovery-next", "Next", false, |s| {
                                s.discovery_offset += PAGE_SIZE;
                            })
                        })),
                );
            }
        }
    }
    let status = (s.error
        || s.pending.is_some()
        || (s.discover
            && s.discoveries.is_some()
            && s.notice != "Search defaults saved on this Mac."))
        .then(|| paragraph(s.notice.clone(), 12.0, if s.error { ERROR } else { SOFT }));
    let footer = row()
        .w_full()
        .gap(7.0)
        .flex_wrap()
        .child(spacer())
        .child(button("cancel-add", "Close", false, State::cancel_add))
        .children((!s.discover).then(submit));
    col()
        .key("add-dialog")
        .labelled_by("add-dialog-heading")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(20.0)
        .items_center()
        .child(
            col()
                .w_full()
                .max_w(610.0)
                .grow(1.0)
                .min_h(0.0)
                .gap(12.0)
                .child(label(title, 22.0, 680.0, INK).key("add-dialog-heading"))
                .child(modes)
                .child(
                    col()
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .child(body),
                )
                .children(pagination)
                .children(status)
                .child(rule())
                .child(footer),
        )
}

fn account_dialog(s: &State) -> El {
    let pane = |content| {
        col()
            .key("account-pane")
            .w_full()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .px(24.0)
            .py(28.0)
            .center_y()
            .scroll(ScrollSpec::default())
            .child(content)
    };
    let base = col()
        .key("account-dialog")
        .labelled_by("account-heading")
        .w_full()
        .min_w(0.0)
        .max_w(510.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .flex_wrap()
                .center_y()
                .child(label("Provider accounts", 23.0, 710.0, INK).key("account-heading"))
                .child(spacer())
                .child(button("close-account", "Done", false, State::close_account)),
        );
    if s.demo {
        return pane(base
            .child(paragraph(
                "This demo uses fictional roles. Open your workspace to connect a drafting provider.",
                13.0, SOFT,
            ))
            .child(row().w_full().justify_end().flex_wrap()
                .child(button("return-to-workspace", "Back to your workspace", true, State::start_fresh))));
    }

    let busy = s.pending.is_some();
    let mut card = base
        .child(paragraph(
            "Optional. ApplyDesk sends a packet only after you review and confirm it.",
            13.0,
            SOFT,
        ))
        .child(
            row()
                .w_full()
                .gap(6.0)
                .flex_wrap()
                .child(
                    active_choice(
                        "provider-chatgpt",
                        "ChatGPT",
                        s.provider_tab == Provider::ChatGpt,
                        |s| s.switch_provider(Provider::ChatGpt),
                    )
                    .disabled(busy),
                )
                .child(
                    active_choice(
                        "provider-claude",
                        "Claude API",
                        s.provider_tab == Provider::Claude,
                        |s| s.switch_provider(Provider::Claude),
                    )
                    .disabled(busy),
                ),
        );
    let mut secondary = None;
    let action = match s.provider_tab {
        Provider::ChatGpt => {
            card = card.child(paragraph(
                "Draft with an eligible ChatGPT plan.",
                13.0,
                SOFT,
            ));
            if let Some(account) = &s.account {
                card = card.child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .padding(10.0)
                        .radius(8.0)
                        .fill(INSET)
                        .border(1.0, STROKE)
                        .child(pill(
                            if account.plan_enabled {
                                "Plan access granted"
                            } else {
                                "Plan access off"
                            },
                            if account.plan_enabled { MINT } else { SOFT },
                        ))
                        .child(paragraph(account.email.clone(), 13.0, INK)),
                );
                secondary =
                    Some(button("sign-out", "Disconnect", false, State::disconnect).disabled(busy));
                if account.plan_enabled {
                    Some(
                        button("manage-usage", "Manage usage ↗", false, |s| {
                            s.visit(auth::USAGE_URL)
                        })
                        .disabled(busy),
                    )
                } else {
                    Some(
                        button(
                            "enable-plan-usage",
                            "Enable plan usage",
                            true,
                            State::connect,
                        )
                        .disabled(busy),
                    )
                }
            } else {
                Some(
                    button("sign-in", "Continue with ChatGPT", true, State::connect).disabled(busy),
                )
            }
        }
        Provider::Claude => {
            card = card.child(paragraph(
                "API billing is separate from Claude subscriptions. Your key stays in Keychain.",
                13.0,
                SOFT,
            ));
            if let Some(account) = &s.claude_account {
                card = card.child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .padding(10.0)
                        .radius(8.0)
                        .fill(INSET)
                        .border(1.0, STROKE)
                        .child(pill("Connected", MINT))
                        .child(paragraph(account.model.clone(), 13.0, INK)),
                );
                secondary = Some(
                    button(
                        "claude-disconnect",
                        "Disconnect",
                        false,
                        State::disconnect_claude,
                    )
                    .disabled(busy),
                );
            } else {
                card = card.child(
                    col()
                        .gap(4.0)
                        .w_full()
                        .child(label("Claude Console API key", 11.0, 610.0, SOFT))
                        .child(
                            col()
                                .h(36.0)
                                .w_full()
                                .padding(7.0)
                                .radius(8.0)
                                .fill(INSET)
                                .border(1.0, STROKE)
                                .child(
                                    text_input(&s.claude_key, TextStyle::new(13.0, 440.0).lh(21.0))
                                        .key("claude-api-key")
                                        .label("Claude Console API key")
                                        .w_full()
                                        .single_line()
                                        .secure()
                                        .color(INK)
                                        .placeholder("Paste an API key", DIM)
                                        .on_edit(|s: &mut State| &mut s.claude_key),
                                ),
                        ),
                );
            }
            card = card.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .flex_wrap()
                    .child(button("claude-console", "Claude Console ↗", false, |s| {
                        s.visit(claude::CONSOLE_KEYS)
                    }))
                    .child(button(
                        "claude-browser",
                        "Claude in browser ↗",
                        false,
                        |s| s.visit("https://claude.ai/"),
                    )),
            );
            s.claude_account.is_none().then(|| {
                button(
                    "claude-connect",
                    "Verify and connect",
                    true,
                    State::connect_claude,
                )
                .disabled(busy)
            })
        }
    };
    if s.error || busy {
        card = card.child(
            col()
                .key("provider-feedback")
                .role("status")
                .w_full()
                .padding(9.0)
                .radius(7.0)
                .fill(INSET)
                .border(1.0, if s.error { ERROR.alpha(0.42) } else { STROKE })
                .child(paragraph(
                    s.notice.clone(),
                    12.0,
                    if s.error { ERROR } else { SOFT },
                )),
        );
    }
    pane(
        card.child(rule()).child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .children(secondary)
                .child(spacer())
                .children(action),
        ),
    )
}

fn fit_dialog(s: &State) -> El {
    let dismiss = |s: &mut State| {
        s.fit_open = false;
        s.error = false;
    };
    let job = s.selected.and_then(|i| s.desk.jobs.get(i));
    let mut card = col()
        .w_full()
        .max_w(520.0)
        .gap(12.0)
        .padding(22.0)
        .key("fit-dialog")
        .labelled_by("fit-heading")
        .child(label("Ask about this role", 22.0, 690.0, INK).key("fit-heading"))
        .children(job.map(|job| paragraph(format!("{} at {}", job.title, job.company), 14.0, INK)))
        .child(paragraph(
            "Shares the posting and your question, not your résumé or notes.",
            13.0,
            SOFT,
        ))
        .child(field(
            "fit-question",
            "Your question",
            &s.fit_question,
            "e.g. Can I work remotely from Florida?",
            |s| &mut s.fit_question,
        ));
    if s.error {
        card = card.child(
            col()
                .key("fit-feedback")
                .role("status")
                .w_full()
                .padding(9.0)
                .radius(7.0)
                .fill(INSET)
                .border(1.0, ERROR.alpha(0.42))
                .child(paragraph(&s.notice, 12.0, ERROR)),
        );
    }
    let mut actions = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .center_y()
        .child(spacer())
        .child(button("cancel-fit", "Cancel", false, dismiss));
    let can_chatgpt = s.can_draft(Provider::ChatGpt);
    let can_claude = s.can_draft(Provider::Claude);
    let empty = s.fit_question.text.trim().is_empty();
    for provider in [Provider::ChatGpt, Provider::Claude] {
        if s.can_draft(provider) {
            actions = actions.child(
                button(
                    format!("fit-with-{}", provider.name()),
                    format!("Review for {}", provider.name()),
                    provider == Provider::ChatGpt || !can_chatgpt,
                    move |s| s.review_fit(provider),
                )
                .disabled(empty || s.pending.is_some()),
            );
        }
    }
    if !can_chatgpt && !can_claude {
        actions = actions.child(button("fit-connect", "Connect a provider", true, |s| {
            s.fit_open = false;
            s.show_account();
        }));
    }
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .child(card.child(rule()).child(actions))
        .scroll(ScrollSpec::default())
}

fn draft_dialog(s: &State) -> El {
    let dismiss = |s: &mut State| {
        if s.pending.is_none() {
            s.draft_preview = None;
            s.draft_output = None;
        }
    };
    let busy = s.pending.is_some();
    let drafting = s.draft_output.is_none();
    let content = s
        .draft_output
        .as_ref()
        .or(s.draft_preview.as_ref())
        .cloned()
        .unwrap_or_default();
    let title = if drafting {
        "Review what you’ll send"
    } else if s.draft_intent == DraftIntent::Resume {
        "Review your résumé draft"
    } else if s.draft_intent == DraftIntent::Fit {
        "Role review"
    } else {
        "Review your draft"
    };
    let subtitle = if drafting {
        format!(
            "Sending shares the text below with {}. It doesn’t submit an application.",
            s.draft_provider.recipient()
        )
    } else {
        "Check the details before using this draft. It hasn’t been saved or sent to an employer."
            .into()
    };
    let mut card = modal("draft-dialog", 610.0, dismiss)
        .labelled_by("draft-heading")
        .child(label(title, 23.0, 710.0, INK).key("draft-heading"))
        .child(paragraph(subtitle, 13.0, SOFT))
        .child(
            col()
                .gap(5.0)
                .w_full()
                .child(label(
                    if drafting { "Packet preview" } else { "Draft" },
                    11.0,
                    610.0,
                    SOFT,
                ))
                .child(
                    col()
                        .key("draft-text-scroll")
                        .w_full()
                        .padding(11.0)
                        .fill(INSET)
                        .radius(8.0)
                        .border(1.0, STROKE)
                        .child(paragraph(content.clone(), 12.0, INK))
                        .scroll(ScrollSpec::default())
                        .h(253.0),
                ),
        );
    if s.error || busy {
        card = card.child(
            col()
                .key("draft-feedback")
                .role("status")
                .w_full()
                .padding(9.0)
                .radius(7.0)
                .fill(INSET)
                .border(1.0, if s.error { ERROR.alpha(0.42) } else { STROKE })
                .child(paragraph(
                    s.notice.clone(),
                    12.0,
                    if s.error { ERROR } else { SOFT },
                )),
        );
    }
    let action = if drafting {
        button(
            "send-draft",
            if busy {
                "Drafting…".into()
            } else {
                format!("Send packet to {}", s.draft_provider.name())
            },
            true,
            State::send_draft,
        )
        .disabled(busy || !s.can_draft(s.draft_provider))
    } else {
        button_tx("copy-ai-draft", "Copy draft", true, move |s, tx| {
            tx.copy_then(content.clone(), |s: &mut State, result, _| match result {
                Ok(()) => {
                    s.draft_output = None;
                    s.notice = "Draft copied".into();
                }
                Err(err) => s.show_error(format!("Could not copy draft: {err:?}")),
            });
            s.error = false;
        })
        .disabled(busy)
    };
    scrim(
        "draft-scrim",
        card.child(rule()).child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .center_y()
                .child(spacer())
                .child(
                    button(
                        "cancel-draft",
                        if drafting { "Cancel" } else { "Close" },
                        false,
                        dismiss,
                    )
                    .disabled(busy),
                )
                .child(action),
        ),
    )
}

fn confirm_application_dialog(s: &State) -> El {
    let dismiss = |s: &mut State| s.confirm_applied = false;
    let job = s.selected.and_then(|index| s.desk.jobs.get(index));
    let card = modal("confirm-dialog", 408.0, dismiss)
        .labelled_by("confirm-heading")
        .child(label("Mark as applied?", 21.0, 700.0, INK).key("confirm-heading"))
        .children(job.map(|job| paragraph(format!("{} at {}", job.title, job.company), 13.0, INK)))
        .child(paragraph(
            "This updates your tracker. It doesn’t submit an application.",
            13.0,
            SOFT,
        ))
        .child(rule())
        .child(
            row()
                .gap(8.0)
                .child(spacer())
                .child(button("cancel-applied", "Not yet", false, dismiss))
                .child(button("confirm-applied", "Mark applied", true, |s| {
                    s.confirm_applied = false;
                    s.set_stage(Stage::Applied);
                })),
        );
    scrim("confirm-scrim", card)
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let window = cx.window_size().0;
    let inset = cx.chrome_insets().leading;
    cx.focus_ring(2.0, 1.0, rgb(0x286a93));
    if s.onboarding {
        return onboarding(window, inset);
    }
    let sidebar = (window * 0.205).clamp(186.0, 254.0);
    let available = window - sidebar - 1.0;
    let document_width = (available - 44.0).min(648.0);
    let workspace = s.screen == Screen::Workspace;
    let title = if workspace {
        s.selected
            .and_then(|i| s.desk.jobs.get(i))
            .filter(|j| matches(s, j))
            .map_or("All roles", |j| &j.title)
    } else {
        "Application board"
    };
    let (title, symbol) = if s.account_open {
        ("Providers", &ACCOUNT)
    } else if s.profile_editor.is_some() {
        ("Work profile", &FILE)
    } else if s.add_open {
        (if s.discover { "Find roles" } else { "Add role" }, &SEARCH)
    } else if s.fit_open {
        ("Role question", &FILE)
    } else {
        (title, if workspace { &FILE } else { &BOARD })
    };
    let bar = row()
        .w_full()
        .h(BAR)
        .px(15.0)
        .gap(7.0)
        .center_y()
        .window_drag()
        .child(icon(symbol, 15.0, DIM))
        .child(
            label(title, 12.5, 510.0, INK)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    let main = if s.account_open {
        account_dialog(s)
    } else if let Some(profile) = profile_ui::dialog(s, cx.window_size().1) {
        profile
    } else if s.add_open {
        dialog(s, cx.window_size().1)
    } else if s.fit_open {
        fit_dialog(s)
    } else if workspace {
        inspector(s, document_width).key("role-document")
    } else {
        board(s, available).key("board-lanes")
    };
    let mut root = row()
        .instant_changes()
        .instant_entrances()
        .w_full()
        .h_full()
        .child(rail(s, sidebar, inset))
        .child(el().w(1.0).h_full().fill(STROKE))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .fill(BG)
                .child(bar)
                .child(rule())
                .child(main)
                .child(status_bar(s)),
        );

    if s.draft_preview.is_some() || s.draft_output.is_some() {
        root = root.child(draft_dialog(s));
    }
    if s.confirm_applied {
        root = root.child(confirm_application_dialog(s));
    }
    root
}

fn init() -> State {
    if rune::extra_args().iter().any(|arg| arg == "--demo") {
        State::preview()
    } else {
        State::load()
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--font-license") {
        print!("{FONT_LICENSE}");
        return;
    }
    rune::prewarm_gpu();
    rune::set_app_id("dev.applydesk.desktop");
    application(init).run();
}

fn shortcuts(s: &mut State, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if key.key == rune::Key::Escape
        && !s.confirm_applied
        && s.draft_preview.is_none()
        && s.draft_output.is_none()
    {
        if s.account_open {
            s.close_account();
        } else if s.profile_editor.is_some() {
            s.profile_editor = None;
            s.error = false;
        } else if s.add_open {
            s.cancel_add();
        } else if s.fit_open {
            s.fit_open = false;
            s.error = false;
        } else if s.tracker_control.take().is_none() {
            return false;
        }
        return true;
    }
    if s.onboarding
        || s.add_open
        || s.account_open
        || s.confirm_applied
        || s.fit_open
        || s.profile_editor.is_some()
        || s.draft_preview.is_some()
        || s.draft_output.is_some()
        || key.mods.shift
        || key.mods.alt
    {
        return false;
    }
    if key.is_command('f') {
        tx.focus("search", true);
    } else if key.is_command('n') {
        s.open_add();
    } else {
        return false;
    }
    true
}

fn application(start: fn() -> State) -> rune::App<State> {
    rune::App::new(AppSpec::<State> {
        min_size: Some((740.0, 590.0)),
        fonts: &[include_bytes!(
            "../assets/fonts/allo/AlloVariableFriendly.ttf"
        )],
        families: ("Allo Variable Friendly", "ui-monospace"),
        setup: Some(|s, wake| s.waker = Some(wake)),
        poll: Some(poll),
        on_key: Some(shortcuts),
        scenes: &[
            ("demo", |s| *s = State::preview()),
            ("board", |s| {
                *s = State::preview();
                s.screen = Screen::Board;
            }),
            ("packet", |s| {
                *s = State::preview();
                s.tab = Tab::Packet;
            }),
            ("followup", |s| {
                *s = State::preview();
                s.tab = Tab::FollowUp;
            }),
            ("onboarding", |s| {
                *s = State::from_desk(Desk::default());
                s.onboarding = true;
            }),
            ("find-roles", |s| {
                *s = State::from_desk(Desk::default());
                s.open_discovery();
                s.keywords = TextEdit::new("Product Designer");
                s.discovery_location = TextEdit::new("San Francisco");
            }),
            ("profile", |s| {
                *s = State::preview();
                s.open_profile();
            }),
            ("outcomes", |s| {
                *s = State::preview();
                s.desk.set_outcome(0, model::Outcome::Offer);
                s.desk.set_outcome(2, model::Outcome::Rejected);
                s.screen = Screen::Board;
            }),
            ("claude-setup", |s| {
                *s = State::from_desk(Desk::default());
                s.account_open = true;
                s.account_checked = true;
                s.claude_checked = true;
                s.provider_tab = Provider::Claude;
            }),
            ("chatgpt-setup", |s| {
                *s = State::from_desk(Desk::default());
                s.account_open = true;
                s.account_checked = true;
            }),
        ],
        ..AppSpec::new("ApplyDesk", SIZE, start, view)
    })
    .titlebar(rune::Titlebar::new(BAR).traffic_lights(13.0, 14.0))
    .window_options(rune::WindowOptions {
        transparent: true,
        ..Default::default()
    })
    .on_close_request(|s: &mut State, _| {
        s.persist_changed();
        if s.disk_dirty {
            rune::CloseResponse::Defer
        } else {
            rune::CloseResponse::Close
        }
    })
    .on_quit_request(|s: &mut State, _| {
        s.persist_changed();
        if s.disk_dirty {
            rune::QuitResponse::Defer
        } else {
            rune::QuitResponse::Quit
        }
    })
    .on_close(|s: &mut State, _| s.persist_changed())
    .color_scheme(rune::ColorScheme::Light)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn click(rt: &mut Runtime<State>, key: &str) {
        rt.frame(0.0);
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("Control missing: {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn cancel_lookup_drops_a_late_import_and_keeps_workspace_unchanged() {
        let mut s = State::preview();
        s.add_open = true;
        let before = s.desk.jobs.len();
        let (tx, rx) = mpsc::channel();
        s.pending = Some(rx);
        s.pending_add = true;
        let mut rt = Runtime::new(
            s,
            view,
            SIZE,
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        click(&mut rt, "cancel-add");
        assert!(!rt.state.add_open);
        assert!(
            tx.send(TaskResult::Import(Job::manual(
                "Late role",
                "Example",
                "https://example.invalid/late"
            )))
            .is_err()
        );
        assert_eq!(rt.state.desk.jobs.len(), before);
    }

    #[test]
    fn editing_search_hides_old_matches_and_discards_inflight_results() {
        let start = || {
            let mut s = State::preview();
            s.open_discovery();
            s.keywords = TextEdit::new("Engineer");
            s.discovery_location = TextEdit::new("Remote");
            s.search_query = Some(s.current_search());
            s.discoveries = Some(model::discovery::fixture_results());
            s
        };
        let mut rt = application(start).headless_runtime(
            SIZE,
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        rt.frame(0.0);
        assert!(rt.find("discovery-0").is_some());
        let (tx, rx) = mpsc::channel();
        rt.state.pending = Some(rx);
        rt.state.pending_add = true;
        rt.state.keywords = TextEdit::new("Illustrator");
        rt.frame(1.0 / 60.0);
        assert!(rt.find("discovery-0").is_none());
        assert!(
            tx.send(TaskResult::Discovery(Ok(
                model::discovery::fixture_results()
            )))
            .is_err()
        );
        assert!(rt.state.pending.is_none());
    }

    #[test]
    fn failed_resume_copy_then_cancel_does_not_save_profile() {
        let mut rt = application(State::preview).headless_runtime(
            SIZE,
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        click(&mut rt, "profile");
        paste(
            &mut rt,
            "profile-linkedin",
            "https://www.linkedin.com/in/example/",
        );
        assert_eq!(
            rt.state.profile_editor.as_ref().unwrap().linkedin.text,
            "https://www.linkedin.com/in/example/"
        );
        // Clear demo evidence so this hits the missing-evidence branch before clipboard.
        rt.state.evidence.clear();
        click(&mut rt, "copy-resume-prompt");
        assert!(rt.state.error);
        assert!(rt.state.desk.profile.linkedin_url.is_empty());
        click(&mut rt, "close-profile");
        assert!(rt.state.desk.profile.linkedin_url.is_empty());
    }

    #[test]
    fn adding_a_role_clears_search_that_would_hide_it() {
        let mut s = State::preview();
        s.search = TextEdit::new("wavelength");
        s.finish_import(Job::manual(
            "Botanist",
            "Example",
            "https://example.invalid/botanist",
        ));
        assert!(s.search.text.is_empty());
        assert!(
            s.selected
                .and_then(|i| s.desk.jobs.get(i))
                .is_some_and(|j| j.title == "Botanist" && matches(&s, j))
        );
    }

    #[test]
    fn cold_start_discovery_needs_only_role_and_location() {
        let mut s = State::from_desk(Desk::default());
        s.desk.profile.target_role = "Product Designer".into();
        s.desk.profile.target_location = "San Francisco".into();
        let mut rt = Runtime::new(
            s,
            view,
            (740.0, 590.0),
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        click(&mut rt, "empty-find");
        assert!(rt.find("keywords").is_some());
        assert!(rt.find("discovery-location").is_some());
        assert!(rt.find("role-url").is_none());
        assert_eq!(rt.state.keywords.text, "Product Designer");
        assert_eq!(rt.state.discovery_location.text, "San Francisco");
        assert!(rt.state.pending.is_none());
        rt.state.discovery_location.clear();
        click(&mut rt, "confirm-add");
        assert!(rt.state.error && rt.state.pending.is_none());
    }

    #[test]
    fn role_question_previews_without_a_request_or_stage_change() {
        let mut s = State::from_desk(Desk::demo());
        let i = s.selected.unwrap();
        let old_stage = s.desk.jobs[i].stage;
        s.account = Some(auth::Account {
            email: "synthetic@example.invalid".into(),
            plan_enabled: true,
        });
        s.open_fit();
        s.fit_question = TextEdit::new("What location should I verify?");
        s.review_fit(Provider::ChatGpt);
        assert!(!s.fit_open && s.pending.is_none());
        assert!(
            s.draft_preview
                .as_ref()
                .unwrap()
                .contains("What location should I verify?")
        );
        assert_eq!(s.desk.jobs[i].stage, old_stage);
        assert!(s.draft_intent == DraftIntent::Fit);
    }

    #[test]
    fn inline_tools_do_not_overlay_or_silently_discard_profile_edits() {
        let mut rt = application(State::preview).headless_runtime(
            (740.0, 590.0),
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        click(&mut rt, "profile");
        assert!(rt.find("profile-dialog").is_some());
        assert!(rt.find("profile-scrim").is_none());
        paste(&mut rt, "profile-resume", "Not saved yet");
        click(&mut rt, "view-board");
        assert!(rt.state.profile_editor.is_some());
        assert!(rt.state.error);
        assert!(rt.state.desk.profile.resume.is_empty());
        click(&mut rt, "close-profile");
        click(&mut rt, "add-role");
        assert!(rt.find("add-dialog").is_some());
        assert!(rt.find("add-scrim").is_none());
        click(&mut rt, "account");
        assert!(rt.state.account_open && !rt.state.add_open);
        assert!(rt.find("account-scrim").is_none());
        assert!(rt.state.pending.is_none()); // demo must remain offline
    }

    #[test]
    fn narrow_workspace_profile_and_keyboard() {
        let mut rt = application(State::preview).headless_runtime(
            (740.0, 590.0),
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        click(&mut rt, "profile");
        paste(&mut rt, "profile-resume", "Example result");
        click(&mut rt, "save-profile");
        assert!(rt.state.desk.profile.resume.contains("Example result"));
        click(&mut rt, "account");
        assert!(rt.find("close-account").is_some() && rt.state.pending.is_none());
        rt.key(rune::KeyEvent {
            key: rune::Key::Escape,
            mods: Default::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.account_open);
        click(&mut rt, "view-board");
        assert!(rt.state.screen == Screen::Board);
        click(&mut rt, "board-job-0");
        assert!(rt.state.screen == Screen::Workspace);
        rt.key(rune::KeyEvent {
            key: rune::Key::Command('n'),
            mods: rune::Mods {
                cmd: true,
                ..Default::default()
            },
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.add_open);
    }

    #[test]
    #[ignore = "Run in release mode to measure input-to-layout CPU time on the target machine"]
    fn measure_workspace_navigation() {
        let mut rt = application(State::preview).headless_runtime(
            SIZE,
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        rt.frame(0.0);
        let mut elapsed = Vec::new();
        for _ in 0..30 {
            for (key, expected) in [
                ("view-board", Screen::Board),
                ("board-job-0", Screen::Workspace),
            ] {
                let (x, y) = rt.find(key).expect("visible navigation target");
                let start = std::time::Instant::now();
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(1.0 / 60.0);
                elapsed.push(start.elapsed().as_secs_f64() * 1000.0);
                assert!(rt.state.screen == expected);
            }
        }
        elapsed.sort_by(f64::total_cmp);
        eprintln!(
            "60 pointer-to-committed-layout transitions: median {:.2} ms, p95 {:.2} ms, max {:.2} ms",
            (elapsed[29] + elapsed[30]) / 2.0,
            elapsed[56],
            elapsed[59]
        );
    }

    #[test]
    fn providers_are_independent_and_switching_erases_the_key_input() {
        let mut s = State::from_desk(Desk::default());
        s.account_checked = true;
        s.claude_checked = true;
        s.account = Some(auth::Account {
            email: "fixture@example.invalid".into(),
            plan_enabled: false,
        });
        let mut rt = Runtime::new(
            s,
            view,
            SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        click(&mut rt, "account");
        assert!(!rt.state.can_draft(Provider::ChatGpt));
        assert!(!rt.state.can_draft(Provider::Claude));
        click(&mut rt, "provider-claude");
        assert!(rt.find("claude-api-key").is_some());
        rt.state.claude_key = TextEdit::new("synthetic input; not a token").secure();
        click(&mut rt, "provider-chatgpt");
        assert!(rt.state.claude_key.text.is_empty());
        assert!(rt.state.account.is_some() && rt.state.claude_account.is_none());
        assert!(rt.state.pending.is_none());
    }
    #[test]
    fn pdf_picker_reads_the_chosen_file_and_never_calls_a_provider() {
        let mut rt = Runtime::new(
            State::preview(),
            view,
            SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        click(&mut rt, "tab-Packet");
        click(&mut rt, "packet-profile");
        click(&mut rt, "import-resume");
        assert!(rt.file_dialog().is_some());
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(1.0 / 60.0);
        assert!(rt.state.pending.is_none());
        let path =
            std::env::temp_dir().join(format!("applydesk-chooser-{}.pdf", std::process::id()));
        std::fs::write(&path, crate::resume_import::tests::pdf(true)).unwrap();
        click(&mut rt, "import-resume");
        rt.resolve_file_dialog(Some(path.clone())).unwrap();
        rt.frame(1.0 / 60.0);
        let got = rt
            .state
            .pending
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(5));
        std::fs::remove_file(path).unwrap();
        match got.unwrap() {
            TaskResult::ResumeImport(Ok(s)) => assert!(s.contains("Synthetic Candidate")),
            _ => panic!("Wrong result from file import"),
        }
        assert!(rt.state.desk.profile.resume.is_empty());
        assert!(rt.state.draft_preview.is_none());
    }
    #[test]
    fn profile_and_outcome_update_without_submitting_or_calling_a_provider() {
        let mut rt = Runtime::new(
            State::preview(),
            view,
            SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        click(&mut rt, "edit-outcome");
        click(&mut rt, "outcome-Offer");
        assert_eq!(rt.state.desk.jobs[0].outcome, model::Outcome::Offer);
        assert_eq!(rt.state.desk.jobs[0].stage, Stage::Ready);
        assert!(rt.state.desk.jobs[0].submitted_on.is_empty());
        click(&mut rt, "tab-Packet");
        click(&mut rt, "packet-profile");
        paste(
            &mut rt,
            "profile-resume",
            "Built a fixture service for tests.",
        );
        click(&mut rt, "save-profile");
        assert!(rt.state.profile_editor.is_none());
        assert!(
            rt.state
                .desk
                .resume_draft_prompt()
                .unwrap()
                .contains("fixture service")
        );
        assert!(rt.state.pending.is_none());
    }
    #[test]
    fn board_search_matches_terms_across_fields_without_the_workspace_filter() {
        let mut state = State::preview();
        let job = &state.desk.jobs[0];
        state.search = TextEdit::new(&format!("{} {}", job.title, job.company));
        state.filter = Some(Stage::Archived);
        assert!(!matches(&state, job));
        state.screen = Screen::Board;
        assert!(matches(&state, job));
        state.search = TextEdit::new("no matching title");
        assert!(!matches(&state, job));
    }

    #[test]
    fn compact_application_confirmation_never_moves_stage_on_cancel() {
        let mut rt = application(State::preview).headless_runtime(
            (740.0, 590.0),
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        let index = rt.state.selected.unwrap();
        let original_stage = rt.state.desk.jobs[index].stage;
        assert_ne!(original_stage, Stage::Applied);
        click(&mut rt, "edit-stage");
        click(&mut rt, "stage-Applied");
        assert!(rt.state.confirm_applied);
        assert_eq!(rt.state.desk.jobs[index].stage, original_stage);
        click(&mut rt, "cancel-applied");
        assert!(!rt.state.confirm_applied);
        assert_eq!(rt.state.desk.jobs[index].stage, original_stage);
        assert!(rt.state.desk.jobs[index].submitted_on.is_empty());
        click(&mut rt, "edit-stage");
        click(&mut rt, "stage-Applied");
        click(&mut rt, "confirm-applied");
        assert_eq!(rt.state.desk.jobs[index].stage, Stage::Applied);
        assert!(rt.state.pending.is_none());
    }

    #[test]
    fn demo_onboarding_board_and_manual_stage_move() {
        let mut s = State::from_desk(Desk::default());
        s.onboarding = true;
        let mut rt = Runtime::new(
            s,
            view,
            SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        click(&mut rt, "open-demo");
        assert!(rt.state.demo && !rt.state.desk.jobs.is_empty());
        click(&mut rt, "view-board");
        assert!(matches!(rt.state.screen, Screen::Board));
        click(&mut rt, "board-job-0");
        assert!(matches!(rt.state.screen, Screen::Workspace));
        click(&mut rt, "edit-stage");
        click(&mut rt, "stage-Applied");
        if rt.state.confirm_applied {
            click(&mut rt, "confirm-applied");
        }
        assert!(rt.state.desk.jobs[0].stage == Stage::Applied);
        click(&mut rt, "tab-Follow-up");
        assert!(matches!(rt.state.tab, Tab::FollowUp));
        assert!(rt.find("save-followup").is_some());
    }

    fn paste(rt: &mut Runtime<State>, key: &str, value: &str) {
        click(rt, key);
        rt.paste(value);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn typed_manual_role_and_follow_up_survive_switching_cards() {
        let mut rt = Runtime::new(
            State::preview(),
            view,
            SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        click(&mut rt, "add-role");
        click(&mut rt, "manual-mode");
        paste(&mut rt, "role-url", "https://example.org/jobs/example");
        paste(&mut rt, "manual-company", "Fiction Corp");
        paste(&mut rt, "manual-title", "UI Test Engineer");
        click(&mut rt, "confirm-add");
        let index = rt.state.selected.unwrap();
        assert_eq!(rt.state.desk.jobs[index].title, "UI Test Engineer");
        assert_eq!(rt.state.desk.jobs[index].stage, Stage::Found);
        click(&mut rt, "edit-stage");
        click(&mut rt, "stage-Applied");
        assert!(rt.state.confirm_applied);
        assert_eq!(rt.state.desk.jobs[index].stage, Stage::Found);
        click(&mut rt, "cancel-applied");
        assert_eq!(rt.state.desk.jobs[index].stage, Stage::Found);
        click(&mut rt, "tab-Follow-up");
        paste(&mut rt, "contacts", "Fictional hiring team");
        paste(&mut rt, "follow-up", "Monday: send a work sample");
        click(&mut rt, "save-followup");
        click(&mut rt, "job-0");
        click(&mut rt, &format!("job-{index}"));
        assert_eq!(rt.state.contacts.text, "Fictional hiring team");
        assert_eq!(rt.state.follow_up.text, "Monday: send a work sample");
    }
}
