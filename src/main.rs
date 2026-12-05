#![forbid(unsafe_code)]

mod auth;
mod claude;
mod model;
mod profile_ui;
mod resume_import;

use model::{Desk, Job, Stage, discover_greenhouse, import_greenhouse, open_job};
use rune::{
    AppSpec, Color, Cx, El, ScrollSpec, TextEdit, TextStyle, Tx, Waker, col, el, row, text,
    text_input,
};
use std::sync::mpsc::{self, Receiver, TryRecvError};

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

const BG: Color = rgb(0x101117);
const RAIL: Color = rgb(0x14151e);
const QUEUE: Color = rgb(0x191a24);
const PANEL: Color = rgb(0x1b1d29);
const INSET: Color = rgb(0x141620);
const HOVER: Color = rgb(0x2a2c3d);
const STROKE: Color = rgb(0x353747);
const FOCUS: Color = rgb(0xa9a6ff);
const INK: Color = rgb(0xf1f1f7);
const SOFT: Color = rgb(0xb5b7cb);
const DIM: Color = rgb(0x9599b0);
const DARK_INK: Color = rgb(0x151425);
const MINT: Color = rgb(0x8ee6bf);
const ERROR: Color = rgb(0xffa6ad);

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
}

enum TaskResult {
    Import(Result<Job, String>),
    Discovery(Result<Vec<Job>, String>),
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
    manual: bool,
    discover: bool,
    keywords: TextEdit,
    discoveries: Vec<Job>,
    profile_editor: Option<profile_ui::Editor>,
    account_open: bool,
    account_checked: bool,
    account: Option<auth::Account>,
    provider_tab: Provider,
    draft_provider: Provider,
    draft_intent: DraftIntent,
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
            manual: false,
            discover: false,
            keywords: TextEdit::new(""),
            discoveries: Vec::new(),
            profile_editor: None,
            account_open: false,
            account_checked: false,
            account: None,
            provider_tab: Provider::ChatGpt,
            draft_provider: Provider::ChatGpt,
            draft_intent: DraftIntent::Application,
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
                s.onboarding = s.desk.jobs.is_empty() && s.desk.evidence.is_empty();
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
    }

    fn start_demo(&mut self) {
        let keep = self.waker.clone();
        *self = Self::preview();
        self.waker = keep;
    }

    fn show_error(&mut self, msg: impl Into<String>) {
        self.error = true;
        self.notice = msg.into();
    }

    fn select(&mut self, index: usize) {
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
        self.notice = message.into();
        if !self.demo {
            if let Err(err) = self.desk.save() {
                self.show_error(err);
            }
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

    fn choose_stage(&mut self, stage: Stage) {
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

    fn begin_import(&mut self, url: String) {
        self.run_in_background("Reading the employer’s public job board…", move || {
            TaskResult::Import(import_greenhouse(&url))
        });
    }

    fn add(&mut self) {
        if self.pending.is_some() {
            return;
        }
        self.error = false;
        if self.discover {
            let board = self.url.text.trim().to_owned();
            let keywords = self.keywords.text.trim().to_owned();
            if board.is_empty() {
                self.show_error("Enter a public Greenhouse board URL or board name.");
                return;
            }
            self.discoveries.clear();
            self.run_in_background("Searching the public board…", move || {
                TaskResult::Discovery(discover_greenhouse(&board, &keywords))
            });
        } else if self.manual {
            self.finish_import(Job::manual(
                &self.title.text,
                &self.company.text,
                &self.url.text,
            ));
        } else {
            let url = self.url.text.trim().to_owned();
            if url.is_empty() {
                self.show_error("Paste an employer’s Greenhouse posting URL.");
                return;
            }
            self.begin_import(url);
        }
    }

    fn show_account(&mut self) {
        self.account_open = true;
        self.switch_provider(Provider::ChatGpt);
    }

    fn close_account(&mut self) {
        self.claude_key.clear();
        self.account_open = false;
        self.error = false;
    }

    fn switch_provider(&mut self, provider: Provider) {
        if self.pending.is_some() {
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
        self.run_in_background("Finish signing in in your browser…", || {
            TaskResult::Account(auth::start_sign_in().map(Some))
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
                })
            },
        );
    }

    fn finish_import(&mut self, result: Result<Job, String>) {
        match result {
            Ok(job) => {
                self.persist_changed();
                let existing = self.desk.jobs.iter().any(|known| known.id == job.id);
                let index = self.desk.upsert(job);
                self.select(index);
                self.filter = None;
                self.screen = Screen::Workspace;
                self.tab = Tab::Overview;
                self.add_open = false;
                self.url.clear();
                self.title.clear();
                self.company.clear();
                self.keywords.clear();
                self.discoveries.clear();
                self.save(if existing {
                    "Listing refreshed. Your notes and stage were kept."
                } else {
                    "Role added to your queue"
                });
            }
            Err(err) => self.show_error(err),
        }
    }

    fn persist_changed(&mut self) {
        let mut changed = self.desk.evidence != self.evidence.text;
        if changed {
            self.desk.evidence.clone_from(&self.evidence.text);
        }
        if let Some(j) = self.selected.and_then(|i| self.desk.jobs.get_mut(i)) {
            if j.notes != self.notes.text
                || j.contacts != self.contacts.text
                || j.follow_up != self.follow_up.text
            {
                j.notes.clone_from(&self.notes.text);
                j.contacts.clone_from(&self.contacts.text);
                j.follow_up.clone_from(&self.follow_up.text);
                changed = true;
            }
        }
        if changed {
            self.save("Changes saved");
        }
    }

    fn save_evidence(&mut self) {
        self.desk.evidence = self.evidence.text.clone();
        if let Some(j) = self.selected.and_then(|i| self.desk.jobs.get_mut(i)) {
            j.notes = self.notes.text.clone();
        }
        self.save("Evidence saved");
    }

    fn save_follow_up(&mut self) {
        if let Some(j) = self.selected.and_then(|i| self.desk.jobs.get_mut(i)) {
            j.contacts = self.contacts.text.clone();
            j.follow_up = self.follow_up.text.clone();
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
    let Some(rx) = &s.pending else {
        return false;
    };
    let result = match rx.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => None,
    };
    s.pending = None;
    match result {
        Some(TaskResult::Import(result)) => s.finish_import(result),
        Some(TaskResult::Discovery(Ok(jobs))) => {
            s.notice = format!(
                "{} matching roles. Select one to import its checklist.",
                jobs.len()
            );
            s.discoveries = jobs;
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
        Stage::Found => rgb(0x9babbc),
        Stage::Ready => FOCUS,
        Stage::Applied => MINT,
        Stage::Interview => rgb(0xf3c998),
        Stage::Archived => DIM,
    }
}

fn pill(value: impl Into<String>, tone: Color) -> El {
    row()
        .h(23.0)
        .px(8.0)
        .center()
        .radius(8.0)
        .fill(tone.alpha(0.13))
        .border(1.0, tone.alpha(0.23))
        .child(label(value, 11.0, 570.0, tone))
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
        .fill(if strong { FOCUS } else { HOVER })
        .border(1.0, if strong { FOCUS } else { STROKE })
        .press_scale(0.98)
        .hover_brightness(if strong { 1.09 } else { 1.18 })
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
                .border(1.0, STROKE)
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
                .border(1.0, STROKE)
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
        .h(31.0)
        .px(10.0)
        .center_y()
        .radius(7.0)
        .fill(if active {
            FOCUS.alpha(0.16)
        } else {
            Color::TRANSPARENT
        })
        .border(
            1.0,
            if active {
                FOCUS.alpha(0.32)
            } else {
                Color::TRANSPARENT
            },
        )
        .on_press(action)
        .child(label(title, 12.0, 620.0, if active { FOCUS } else { SOFT }))
}

fn nav_entry(
    key: String,
    title: &str,
    count: usize,
    tone: Color,
    active: bool,
    action: impl Fn(&mut State) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(format!("{title}, {count} roles"))
        .focusable(true)
        .hit()
        .w_full()
        .h(35.0)
        .px(9.0)
        .gap(9.0)
        .center_y()
        .radius(8.0)
        .fill(if active { HOVER } else { Color::TRANSPARENT })
        .border(1.0, if active { STROKE } else { Color::TRANSPARENT })
        .on_press(action)
        .child(el().size(6.0, 6.0).radius(3.0).fill(tone))
        .child(label(
            title,
            13.0,
            if active { 660.0 } else { 500.0 },
            if active { INK } else { SOFT },
        ))
        .child(spacer())
        .child(label(count.to_string(), 12.0, 530.0, tone))
}

fn rail(s: &State) -> El {
    let active = s.screen == Screen::Workspace;
    let mut stages = col().gap(4.0).w_full().child(nav_entry(
        "filter-all".into(),
        "All roles",
        s.desk.jobs.len(),
        FOCUS,
        active && s.filter.is_none(),
        |s| s.set_filter(None),
    ));
    for stage in Stage::ALL {
        let n = s.desk.jobs.iter().filter(|j| j.stage == stage).count();
        stages = stages.child(nav_entry(
            format!("filter-{}", stage.label()),
            stage.label(),
            n,
            stage_tone(stage),
            active && s.filter == Some(stage),
            move |s| s.set_filter(Some(stage)),
        ));
    }
    col()
        .w(196.0)
        .h_full()
        .padding(15.0)
        .gap(16.0)
        .fill(RAIL)
        .child(
            row()
                .h(36.0)
                .gap(9.0)
                .center_y()
                .child(
                    row()
                        .size(30.0, 30.0)
                        .center()
                        .radius(9.0)
                        .fill(FOCUS)
                        .child(label("A", 16.0, 750.0, DARK_INK)),
                )
                .child(
                    col()
                        .gap(0.0)
                        .child(label("ApplyDesk", 17.0, 730.0, INK))
                        .child(label("JOB SEARCH WORKSPACE", 8.0, 650.0, DIM)),
                ),
        )
        .child(rule())
        .child(
            col()
                .gap(6.0)
                .child(label("VIEWS", 10.0, 680.0, DIM))
                .child(active_choice("view-queue", "▤  Queue", active, |s| {
                    s.screen = Screen::Workspace
                }))
                .child(active_choice("view-board", "▦  Board", !active, |s| {
                    s.screen = Screen::Board
                })),
        )
        .child(
            col()
                .gap(7.0)
                .child(label("PIPELINE", 10.0, 680.0, DIM))
                .child(stages),
        )
        .child(spacer())
        .child(
            col()
                .padding(10.0)
                .gap(3.0)
                .radius(8.0)
                .fill(INSET)
                .border(1.0, STROKE)
                .child(label(
                    if s.demo {
                        "Sample workspace"
                    } else {
                        "On this Mac"
                    },
                    12.0,
                    630.0,
                    INK,
                ))
                .child(paragraph(
                    if s.demo {
                        "Fictional jobs. No changes saved."
                    } else {
                        "No sign-in. You submit each application."
                    },
                    11.0,
                    DIM,
                )),
        )
        .children(s.demo.then(|| {
            button(
                "exit-demo",
                "Back to your workspace",
                false,
                State::start_fresh,
            )
        }))
}

fn matches(s: &State, j: &Job) -> bool {
    let q = s.search.text.trim().to_lowercase();
    s.filter.is_none_or(|f| j.stage == f)
        && (q.is_empty()
            || [&j.title, &j.company, &j.location]
                .iter()
                .any(|v| v.to_lowercase().contains(&q)))
}

fn initial(value: &str) -> String {
    value.chars().next().unwrap_or('•').to_uppercase().collect()
}

fn queue(s: &State) -> El {
    let mut rows = col().gap(5.0).w_full();
    let mut n = 0;
    for (i, j) in s
        .desk
        .jobs
        .iter()
        .enumerate()
        .filter(|(_, j)| matches(s, j))
    {
        n += 1;
        let on = s.selected == Some(i);
        rows = rows.child(
            row()
                .key(format!("job-{i}"))
                .role("button")
                .label(format!("{} at {}", j.title, j.company))
                .focusable(true)
                .hit()
                .w_full()
                .h(67.0)
                .px(9.0)
                .gap(8.0)
                .center_y()
                .radius(9.0)
                .fill(if on { HOVER } else { Color::TRANSPARENT })
                .border(
                    1.0,
                    if on {
                        FOCUS.alpha(0.40)
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .on_press(move |s: &mut State| {
                    s.persist_changed();
                    s.select(i);
                    s.tab = Tab::Overview;
                })
                .child(
                    row()
                        .size(29.0, 29.0)
                        .radius(8.0)
                        .center()
                        .fill(stage_tone(j.stage).alpha(0.15))
                        .child(label(initial(&j.company), 13.0, 690.0, stage_tone(j.stage))),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(j.title.clone(), 12.0, 650.0, INK).w_full().wrap())
                        .child(label(j.company.clone(), 11.0, 450.0, DIM).w_full().wrap()),
                ),
        );
    }
    if n == 0 {
        rows = rows.child(
            col()
                .gap(5.0)
                .padding(12.0)
                .child(label("No roles here", 13.0, 630.0, INK))
                .child(paragraph("Add a role or choose another filter.", 12.0, DIM)),
        );
    }
    col()
        .w(268.0)
        .h_full()
        .padding(13.0)
        .gap(12.0)
        .fill(QUEUE)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(label(
                    s.filter.map_or("All roles", Stage::label),
                    20.0,
                    710.0,
                    INK,
                ))
                .child(spacer())
                .child(pill(n.to_string(), SOFT)),
        )
        .child(field(
            "search",
            "Find a role",
            &s.search,
            "Search title or company",
            |s| &mut s.search,
        ))
        .child(rows.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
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

fn date_card(title: &str, value: &str) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(5.0)
        .padding(10.0)
        .radius(9.0)
        .fill(INSET)
        .border(1.0, STROKE)
        .child(label(title, 10.0, 620.0, DIM))
        .child(label(date_value(value), 13.0, 650.0, INK))
}

fn overview(j: &Job, demo: bool) -> El {
    let mut fields = col().gap(2.0).w_full();
    for (i, q) in j.questions.iter().enumerate() {
        fields = fields.child(
            row()
                .key(format!("question-{i}"))
                .w_full()
                .px(10.0)
                .py(7.0)
                .gap(9.0)
                .center_y()
                .fill(if i % 2 == 0 { INSET } else { PANEL })
                .radius(6.0)
                .child(paragraph(q.label.clone(), 12.0, INK).grow(1.0).min_w(0.0))
                .child(pill(
                    if q.required { "Required" } else { "Optional" },
                    if q.required { FOCUS } else { DIM },
                )),
        );
    }
    if j.questions.is_empty() {
        fields = fields.child(paragraph(
            "No fields were imported. Open the employer form to check its requirements.",
            12.0,
            DIM,
        ));
    }
    col()
        .gap(13.0)
        .w_full()
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(date_card("First published", &j.first_published))
                .child(date_card("Employer updated", &j.updated_at))
                .child(date_card("First seen here", &j.first_seen)),
        )
        .child(
            col()
                .gap(5.0)
                .child(label("Application checklist", 16.0, 680.0, INK))
                .child(paragraph(
                    if demo {
                        "Example questions for a fictional role."
                    } else {
                        "Check the live employer form before submitting."
                    },
                    12.0,
                    DIM,
                )),
        )
        .child(fields)
}

fn packet(s: &State) -> El {
    let chatgpt = s.can_draft(Provider::ChatGpt);
    let claude = s.can_draft(Provider::Claude);
    col()
        .gap(11.0)
        .w_full()
        .child(
            row()
                .w_full()
                .center_y()
                .child(label("Prepare your packet", 17.0, 700.0, INK))
                .child(spacer())
                .child(button(
                    "packet-profile",
                    "Profile",
                    false,
                    State::open_profile,
                )),
        )
        .child(paragraph(
            "Use examples from your own work. Your notes only leave this app if you share them.",
            13.0,
            SOFT,
        ))
        .child(note_field(
            "evidence",
            "Reusable evidence",
            &s.evidence,
            "What you built, your role and the result",
            |s| &mut s.evidence,
        ))
        .child(note_field(
            "role-notes",
            "Notes for this role",
            &s.notes,
            "Fit, gaps, draft answers and the résumé you’ll use",
            |s| &mut s.notes,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(button(
                    "save-evidence",
                    "Save notes",
                    false,
                    State::save_evidence,
                ))
                .child(button_tx(
                    "copy-packet",
                    "Copy packet",
                    true,
                    State::copy_packet,
                ))
                .children(chatgpt.then(|| {
                    button("review-draft", "Review for ChatGPT", false, |s| {
                        s.review_draft(Provider::ChatGpt)
                    })
                }))
                .children(claude.then(|| {
                    button("review-claude", "Review for Claude", false, |s| {
                        s.review_draft(Provider::Claude)
                    })
                })),
        )
        .children((!s.demo && !chatgpt && !claude).then(|| {
            button(
                "packet-providers",
                "Connect a drafting provider",
                false,
                State::show_account,
            )
        }))
}

fn followup(s: &State) -> El {
    let draft = s.selected.and_then(|i| s.desk.follow_up_draft(i));
    col().gap(11.0).w_full()
        .child(label("Keep the conversation in view", 17.0, 700.0, INK))
        .child(paragraph("Record who you spoke with and the date or action you owe. This stays on this Mac and won’t send reminders or messages.", 13.0, SOFT))
        .child(note_field("contacts", "Contacts", &s.contacts,
            "Recruiter or hiring manager, contact details, context", |s| &mut s.contacts))
        .child(note_field("follow-up", "Next follow-up", &s.follow_up,
            "Date, next step, and anything to prepare", |s| &mut s.follow_up))
        .child(row().gap(8.0).child(button("save-followup", "Save follow-up", true, State::save_follow_up))
            .children(draft.map(|draft| button_tx("copy-follow-up", "Copy follow-up draft", false, move |_, tx| {
                tx.copy_then(draft.clone(), |s: &mut State, result, _| match result {
                    Ok(()) => { s.notice = "Follow-up draft copied. Nothing was sent.".into(); s.error = false; },
                    Err(err) => s.show_error(format!("Could not copy draft: {err:?}")),
                });
            }))))
}

fn status_bar(s: &State) -> El {
    let tone = if s.error { ERROR } else { DIM };
    row()
        .h(31.0)
        .w_full()
        .px(15.0)
        .gap(8.0)
        .center_y()
        .fill(RAIL)
        .child(
            el().size(5.0, 5.0)
                .radius(2.5)
                .fill(if s.error { ERROR } else { MINT }),
        )
        .child(label(s.notice.clone(), 11.0, 540.0, tone).w_full().wrap())
}

fn inspector(s: &State) -> El {
    let job = s
        .selected
        .and_then(|i| s.desk.jobs.get(i))
        .filter(|j| matches(s, j));
    let Some(j) = job else {
        return col().grow(1.0).min_w(0.0).h_full().center().fill(PANEL)
            .child(col().w(370.0).gap(10.0).padding(22.0)
                .child(label("Your search starts here", 23.0, 720.0, INK))
                .child(paragraph("Paste a Greenhouse job link to check what the employer asks for, or add any other listing manually.", 14.0, SOFT))
                .child(row().child(button("empty-add", "Add your first role", true, |s| s.add_open = true))));
    };
    let mut stages = row().w_full().gap(5.0).center_y();
    for stage in Stage::ALL {
        stages = stages.child(active_choice(
            format!("stage-{}", stage.label()),
            stage.label(),
            j.stage == stage,
            move |s| s.choose_stage(stage),
        ));
    }
    let mut tabs = row().w_full().gap(4.0);
    for (tab, title) in [
        (Tab::Overview, "Overview"),
        (Tab::Packet, "Packet"),
        (Tab::FollowUp, "Follow-up"),
    ] {
        tabs = tabs.child(active_choice(
            format!("tab-{title}"),
            title,
            s.tab == tab,
            move |s| s.tab = tab,
        ));
    }
    let mut header = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            row()
                .size(36.0, 36.0)
                .center()
                .radius(10.0)
                .fill(FOCUS.alpha(0.14))
                .border(1.0, FOCUS.alpha(0.24))
                .child(label(initial(&j.company), 17.0, 690.0, FOCUS)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(j.company.clone(), 13.0, 620.0, SOFT).w_full().wrap())
                .child(paragraph(j.location.clone(), 11.0, DIM)),
        )
        .child(pill(j.stage.label(), stage_tone(j.stage)));
    if !s.demo {
        let url = j.url.clone();
        header = header.child(button(
            "official",
            "Employer posting ↗",
            false,
            move |s| s.visit(&url),
        ));
    }
    let body = match s.tab {
        Tab::Overview => overview(j, s.demo).child(profile_ui::outcomes(j)),
        Tab::Packet => packet(s),
        Tab::FollowUp => followup(s),
    };
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .padding(17.0)
        .gap(10.0)
        .gradient(rgb(0x202333), PANEL)
        .child(header)
        .child(label(j.title.clone(), 27.0, 740.0, INK).w_full().wrap())
        .child(stages)
        .children(
            (!j.submitted_on.is_empty())
                .then(|| label(format!("Submitted {}", j.submitted_on), 11.0, 560.0, MINT)),
        )
        .child(rule())
        .child(tabs)
        .child(body.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
}

fn board(s: &State) -> El {
    let mut columns = row().w_full().grow(1.0).min_h(0.0).gap(8.0);
    for stage in Stage::ALL {
        let mut cards = col().gap(6.0).w_full();
        let mut count = 0;
        for (i, j) in s
            .desk
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| j.stage == stage)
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
                    .min_h(63.0)
                    .padding(8.0)
                    .gap(3.0)
                    .radius(8.0)
                    .fill(QUEUE)
                    .border(1.0, STROKE)
                    .on_press(move |s: &mut State| {
                        s.filter = None;
                        s.search.clear();
                        s.select(i);
                        s.tab = Tab::Overview;
                        s.screen = Screen::Workspace;
                    })
                    .child(label(j.title.clone(), 12.0, 630.0, INK).w_full().wrap())
                    .child(paragraph(j.company.clone(), 11.0, DIM))
                    .children(profile_ui::outcome_badge(j))
                    .children(
                        (!j.follow_up.is_empty() && j.outcome == model::Outcome::None)
                            .then(|| label("Follow-up noted", 10.0, 580.0, MINT)),
                    ),
            );
        }
        if count == 0 {
            cards = cards.child(paragraph("No roles", 11.0, DIM));
        }
        columns = columns.child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .padding(7.0)
                .gap(9.0)
                .fill(INSET)
                .border(1.0, STROKE)
                .radius(10.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(5.0)
                        .child(el().size(6.0, 6.0).radius(3.0).fill(stage_tone(stage)))
                        .child(label(stage.label(), 12.0, 660.0, INK))
                        .child(spacer())
                        .child(label(count.to_string(), 11.0, 570.0, stage_tone(stage))),
                )
                .child(cards.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0)),
        );
    }
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .padding(14.0)
        .gap(8.0)
        .fill(PANEL)
        .child(label("Application board", 23.0, 730.0, INK))
        .child(paragraph(
            "Open a card to move it or log your follow-up. Mark Applied only after you submit.",
            12.0,
            SOFT,
        ))
        .child(columns)
}

fn onboarding() -> El {
    let step = |number: &str, title: &str, body: &str| {
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(
                row()
                    .size(24.0, 24.0)
                    .radius(8.0)
                    .center()
                    .fill(FOCUS.alpha(0.17))
                    .child(label(number, 11.0, 680.0, FOCUS)),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(label(title, 13.0, 650.0, INK))
                    .child(paragraph(body, 12.0, SOFT)),
            )
    };
    col().w_full().h_full().center().fill(BG).child(
        col()
            .w(482.0)
            .padding(26.0)
            .gap(15.0)
            .radius(15.0)
            .fill(PANEL)
            .border(1.0, STROKE)
            .child(pill("LOCAL WORKSPACE", MINT))
            .child(label("Welcome to ApplyDesk", 30.0, 760.0, INK))
            .child(paragraph(
                "A place to prepare good applications and keep track of what you actually send.",
                15.0,
                SOFT,
            ))
            .child(rule())
            .child(step(
                "1",
                "Find a role",
                "Import a public Greenhouse URL or add any role manually.",
            ))
            .child(step(
                "2",
                "Prepare what you need",
                "Review the employer’s questions and collect your own evidence.",
            ))
            .child(step(
                "3",
                "Apply yourself",
                "Submit on the employer’s site, then move the card to Applied.",
            ))
            .child(
                row()
                    .gap(8.0)
                    .child(button(
                        "start-fresh",
                        "Start fresh",
                        true,
                        State::start_fresh,
                    ))
                    .child(button(
                        "open-demo",
                        "Try fictional demo",
                        false,
                        State::start_demo,
                    )),
            ),
    )
}

fn scrim(key: &'static str, card: El) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.55))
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
}

fn dialog(s: &State) -> El {
    let mut card = modal("add-dialog", 490.0, |s| {
        if s.pending.is_none() {
            s.add_open = false;
        }
    })
    .child(label("Add a role", 23.0, 710.0, INK))
    .child(
        row()
            .gap(6.0)
            .child(active_choice(
                "import-mode",
                "Greenhouse URL",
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
                "Search a board",
                s.discover,
                |s| {
                    if s.pending.is_none() {
                        s.manual = false;
                        s.discover = true;
                        s.error = false;
                    }
                },
            ))
            .child(active_choice("manual-mode", "Manual", s.manual, |s| {
                if s.pending.is_none() {
                    s.manual = true;
                    s.discover = false;
                    s.error = false;
                }
            })),
    )
    .child(field(
        "role-url",
        if s.discover {
            "Greenhouse board"
        } else {
            "Employer URL"
        },
        &s.url,
        if s.discover {
            "Board name or https://job-boards.greenhouse.io/company"
        } else if s.manual {
            "https://company.example/careers/role"
        } else {
            "https://job-boards.greenhouse.io/company/jobs/…"
        },
        |s| &mut s.url,
    ));
    if s.manual {
        card = card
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
    if s.discover {
        card = card.child(field(
            "keywords",
            "Keywords (optional)",
            &s.keywords,
            "e.g. design remote",
            |s| &mut s.keywords,
        ));
        if !s.discoveries.is_empty() {
            let mut list = col().gap(4.0).w_full();
            for (i, job) in s.discoveries.iter().enumerate() {
                let url = job.url.clone();
                list = list.child(
                    row()
                        .key(format!("discovery-{i}"))
                        .role("button")
                        .label(format!("Import {}", job.title))
                        .focusable(true)
                        .hit()
                        .w_full()
                        .px(8.0)
                        .py(6.0)
                        .gap(6.0)
                        .center_y()
                        .radius(7.0)
                        .fill(INSET)
                        .border(1.0, STROKE)
                        .hover_fill(HOVER)
                        .on_press(move |s: &mut State| s.begin_import(url.clone()))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(2.0)
                                .child(label(job.title.clone(), 12.0, 630.0, INK).w_full().wrap())
                                .child(paragraph(job.location.clone(), 11.0, DIM)),
                        )
                        .child(label("Import →", 11.0, 600.0, FOCUS)),
                );
            }
            card = card.child(list.scroll(ScrollSpec::default()).h(185.0));
        }
    }
    if s.error || s.pending.is_some() || s.discover {
        card = card.child(paragraph(
            s.notice.clone(),
            12.0,
            if s.error { ERROR } else { SOFT },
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
    card = card.child(
        row()
            .gap(7.0)
            .child(spacer())
            .child(button("cancel-add", "Cancel", false, |s| {
                if s.pending.is_none() {
                    s.add_open = false;
                    s.error = false;
                }
            }))
            .child(button("confirm-add", action, true, State::add)),
    );
    scrim("add-scrim", card)
}

fn account_dialog(s: &State) -> El {
    let mut card = modal("account-dialog", 475.0, State::close_account)
        .child(label("Drafting providers", 23.0, 710.0, INK))
        .child(paragraph("Optional. You can search, prepare and track applications without connecting a provider.", 13.0, SOFT))
        .child(row().gap(6.0)
            .child(active_choice("provider-chatgpt", "ChatGPT", s.provider_tab == Provider::ChatGpt, |s| s.switch_provider(Provider::ChatGpt)))
            .child(active_choice("provider-claude", "Claude API", s.provider_tab == Provider::Claude, |s| s.switch_provider(Provider::Claude))));
    let action = match s.provider_tab {
        Provider::ChatGpt => {
            card = card.child(paragraph("Sign in with ChatGPT to draft on an eligible plan. You review each packet before sending it.", 13.0, SOFT));
            if s.pending.is_some() {
                pill("Working…", FOCUS)
            } else if let Some(account) = &s.account {
                card = card
                    .child(paragraph(account.email.clone(), 13.0, INK))
                    .child(paragraph(
                        if account.plan_enabled {
                            "Plan access granted"
                        } else {
                            "Signed in, but plan usage was not granted."
                        },
                        12.0,
                        SOFT,
                    ));
                button("sign-out", "Disconnect", false, State::disconnect)
            } else {
                button("sign-in", "Sign in with ChatGPT", true, State::connect)
            }
        }
        Provider::Claude => {
            card = card.child(paragraph("Claude API is billed separately from Claude subscriptions. Use a developer API key from Claude Console. The key stays in macOS Keychain.", 13.0, SOFT))
                .child(button("claude-console", "Open Claude Console ↗", false, |s| s.visit(claude::CONSOLE_KEYS)));
            card = card.child(paragraph("Using a Claude subscription instead? Copy your packet and paste it yourself. ApplyDesk does not receive your login.", 12.0, SOFT))
                .child(button("claude-browser", "Open Claude in browser ↗", false, |s| s.visit("https://claude.ai/")));
            if s.pending.is_some() {
                pill("Working…", FOCUS)
            } else if let Some(account) = &s.claude_account {
                card = card.child(paragraph(
                    format!("Connected · {}", account.model),
                    12.0,
                    INK,
                ));
                button(
                    "claude-disconnect",
                    "Disconnect",
                    false,
                    State::disconnect_claude,
                )
            } else {
                card = card.child(
                    col()
                        .h(37.0)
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
                                .placeholder("Paste a Claude Console API key", DIM)
                                .on_edit(|s: &mut State| &mut s.claude_key),
                        ),
                );
                button(
                    "claude-connect",
                    "Verify and connect",
                    true,
                    State::connect_claude,
                )
            }
        }
    };
    if s.error || s.pending.is_some() {
        card = card.child(paragraph(
            s.notice.clone(),
            12.0,
            if s.error { ERROR } else { SOFT },
        ));
    }
    scrim(
        "account-scrim",
        card.child(
            row()
                .gap(8.0)
                .center_y()
                .child(action)
                .child(spacer())
                .child(button("close-account", "Done", false, State::close_account)),
        ),
    )
}

fn draft_dialog(s: &State) -> El {
    let dismiss = |s: &mut State| {
        if s.pending.is_none() {
            s.draft_preview = None;
            s.draft_output = None;
        }
    };
    let drafting = s.draft_output.is_none();
    let content = s
        .draft_output
        .as_ref()
        .or(s.draft_preview.as_ref())
        .cloned()
        .unwrap_or_default();
    let mut card = modal("draft-dialog", 630.0, dismiss)
        .child(label(if drafting { "Review what you’ll send" } else if s.draft_intent == DraftIntent::Resume { "Review your résumé draft" } else { "Review your draft" }, 23.0, 710.0, INK))
        .child(paragraph(if drafting { format!("Send this exact packet to {} only if you’re comfortable sharing it. No employer sees it, and nothing is submitted.", s.draft_provider.recipient()) }
            else { "Check every claim. This draft hasn’t been saved or sent to any employer.".into() }, 13.0, SOFT))
        .child(col().w_full().padding(10.0).fill(INSET).radius(8.0).border(1.0, STROKE)
            .child(paragraph(content.clone(), 12.0, INK))
            .scroll(ScrollSpec::default()).h(280.0));
    if s.error || s.pending.is_some() {
        card = card.child(paragraph(
            s.notice.clone(),
            12.0,
            if s.error { ERROR } else { SOFT },
        ));
    }
    let action = if drafting {
        button(
            "send-draft",
            if s.pending.is_some() {
                "Drafting…".into()
            } else {
                format!("Send packet to {}", s.draft_provider.name())
            },
            true,
            State::send_draft,
        )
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
    };
    scrim(
        "draft-scrim",
        card.child(
            row()
                .gap(8.0)
                .child(spacer())
                .child(button(
                    "cancel-draft",
                    if drafting { "Cancel" } else { "Close" },
                    false,
                    dismiss,
                ))
                .child(action),
        ),
    )
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    if s.onboarding {
        return onboarding();
    }
    let main = match s.screen {
        Screen::Workspace => row()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .gap(1.0)
            .fill(STROKE)
            .child(queue(s))
            .child(inspector(s)),
        Screen::Board => board(s),
    };
    let mut root = col()
        .w_full()
        .h_full()
        .fill(BG)
        .child(
            row()
                .w_full()
                .h(47.0)
                .center_y()
                .px(15.0)
                .gap(9.0)
                .fill(BG)
                .child(label("Workspace", 13.0, 660.0, INK))
                .child(label("/", 12.0, 500.0, DIM))
                .child(label(
                    if s.screen == Screen::Board {
                        "Board"
                    } else {
                        "Queue"
                    },
                    13.0,
                    540.0,
                    SOFT,
                ))
                .child(spacer())
                .children(s.demo.then(|| pill("FICTIONAL DEMO", MINT)))
                .children(
                    (!s.demo).then(|| button("account", "Providers", false, State::show_account)),
                )
                .children(
                    (!s.demo).then(|| button("profile", "Profile", false, State::open_profile)),
                )
                .child(button("add-role", "+ Add role", true, |s| {
                    s.add_open = true;
                    s.error = false;
                })),
        )
        .child(rule())
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(1.0)
                .fill(STROKE)
                .child(rail(s))
                .child(main),
        )
        .child(rule())
        .child(status_bar(s));
    if let Some(profile) = profile_ui::dialog(s) {
        root = root.child(profile);
    }
    if s.add_open {
        root = root.child(dialog(s));
    }
    if s.account_open {
        root = root.child(account_dialog(s));
    }
    if s.draft_preview.is_some() || s.draft_output.is_some() {
        root = root.child(draft_dialog(s));
    }
    if s.confirm_applied {
        root = root.child(el().key("confirm-scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::BLACK.alpha(0.55)).center()
            .child(col().key("confirm-dialog").modal(true, |s: &mut State| s.confirm_applied = false)
                .w(390.0).padding(20.0).gap(11.0).radius(13.0).fill(PANEL).border(1.0, STROKE)
                .child(label("Did you submit it?", 20.0, 700.0, INK))
                .child(paragraph("ApplyDesk does not send applications. Confirm only once the employer’s form shows your submission went through.", 13.0, SOFT))
                .child(row().gap(8.0).child(spacer())
                    .child(button("cancel-applied", "Not yet", false, |s| s.confirm_applied = false))
                    .child(button("confirm-applied", "Yes, I submitted", true, |s| { s.confirm_applied = false; s.set_stage(Stage::Applied); })))));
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
    rune::set_app_id("dev.applydesk.desktop");
    rune::App::new(AppSpec::<State> {
        min_size: Some((1000.0, 660.0)),
        setup: Some(|s, wake| s.waker = Some(wake)),
        poll: Some(poll),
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
            ("onboarding", |s| {
                *s = State::from_desk(Desk::default());
                s.onboarding = true;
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
        ..AppSpec::new("ApplyDesk", SIZE, init, view)
    })
    .color_scheme(rune::ColorScheme::Dark)
    .run();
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
