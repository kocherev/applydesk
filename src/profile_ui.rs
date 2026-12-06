use super::*;
use crate::model::{CandidateProfile, Outcome, WorkMode};

pub(super) struct Editor {
    pub resume: TextEdit,
    pub facts: TextEdit,
    pub linkedin: TextEdit,
    pub target: TextEdit,
    pub location: TextEdit,
    pub mode: WorkMode,
}
impl From<&CandidateProfile> for Editor {
    fn from(p: &CandidateProfile) -> Self {
        Self {
            resume: TextEdit::new(&p.resume),
            facts: TextEdit::new(&p.facts),
            linkedin: TextEdit::new(&p.linkedin_url),
            target: TextEdit::new(&p.target_role),
            location: TextEdit::new(&p.target_location),
            mode: p.work_mode,
        }
    }
}
impl Editor {
    pub fn profile(&self) -> CandidateProfile {
        CandidateProfile {
            resume: self.resume.text.clone(),
            facts: self.facts.text.clone(),
            linkedin_url: self.linkedin.text.clone(),
            target_role: self.target.text.clone(),
            target_location: self.location.text.clone(),
            work_mode: self.mode,
            ..CandidateProfile::default()
        }
    }
}

impl State {
    pub(super) fn open_profile(&mut self) {
        if self.pending.is_some() {
            return;
        }
        self.profile_editor = Some(Editor::from(&self.desk.profile));
        self.error = false;
    }

    fn import_resume(&mut self, tx: &mut Tx) {
        if self.pending.is_some() || self.profile_editor.is_none() {
            return;
        }
        if self
            .profile_editor
            .as_ref()
            .is_some_and(|e| !e.resume.text.trim().is_empty())
        {
            self.show_error("Clear the résumé box before importing a replacement.");
            return;
        }
        let options = rune::FileDialogOptions {
            title: "Choose a résumé or LinkedIn PDF".into(),
            ..Default::default()
        }
        .filter("PDF", &["pdf"])
        .add_to_recent(false);
        tx.open_file(options, |s: &mut State, result, _| match result {
            Ok(Some(path)) if s.profile_editor.is_some() => s
                .run_in_background("Reading the chosen PDF on this Mac…", move || {
                    TaskResult::ResumeImport(crate::resume_import::read_resume_pdf(&path))
                }),
            Ok(_) => {}
            Err(_) => {
                s.show_error("Could not open the file picker. You can paste the text instead.")
            }
        });
    }

    fn close_profile(&mut self) {
        self.profile_editor = None;
        self.error = false;
    }

    fn keep_profile(&mut self) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let Some(edit) = &self.profile_editor else {
            return false;
        };
        let prior = self.desk.profile.clone();
        if let Err(e) = self.desk.set_profile(edit.profile()) {
            self.show_error(e);
            return false;
        }
        self.save("Profile saved on this Mac");
        if self.error {
            self.desk.profile = prior;
            return false;
        }
        true
    }

    fn save_profile(&mut self) {
        if self.keep_profile() {
            self.close_profile();
        }
    }

    fn unsaved_resume_prompt(&mut self) -> Option<String> {
        if self.pending.is_some() {
            return None;
        }
        let mut snapshot = self.desk.clone();
        let editor = self.profile_editor.as_ref()?;
        if let Err(err) = snapshot.set_profile(editor.profile()) {
            self.show_error(err);
            return None;
        }
        snapshot.evidence.clone_from(&self.evidence.text);
        if let Some(prompt) = snapshot.resume_draft_prompt() {
            Some(prompt)
        } else {
            self.show_error("Add résumé text or a few confirmed facts first.");
            None
        }
    }

    fn copy_resume_prompt(&mut self, tx: &mut Tx) {
        let Some(content) = self.unsaved_resume_prompt() else {
            return;
        };
        tx.copy_then(content, |s: &mut State, outcome, _| match outcome {
            Ok(()) => {
                s.error = false;
                s.notice =
                    "Résumé prompt copied. Save separately to keep your profile edits.".into();
            }
            Err(_) => s.show_error("Could not copy the résumé prompt."),
        });
    }

    fn review_resume(&mut self, provider: Provider) {
        if !self.can_draft(provider) {
            return;
        }
        let Some(content) = self.unsaved_resume_prompt() else {
            return;
        };
        self.error = false;
        self.draft_provider = provider;
        self.draft_intent = DraftIntent::Resume;
        self.draft_output = None;
        self.draft_preview = Some(content);
    }

    pub(super) fn choose_outcome(&mut self, outcome: Outcome) {
        let Some(index) = self.selected else {
            return;
        };
        self.desk.set_outcome(index, outcome);
        self.save("Application outcome updated");
    }
}

pub(super) fn dialog(s: &State, window_height: f32) -> Option<El> {
    let edit = s.profile_editor.as_ref()?;
    let mut modes = row().gap(4.0).flex_wrap();
    for mode in WorkMode::ALL {
        modes = modes.child(active_choice(
            format!("profile-mode-{}", mode.label()),
            mode.label(),
            edit.mode == mode,
            move |s| {
                if let Some(editor) = &mut s.profile_editor {
                    editor.mode = mode;
                }
            },
        ));
    }
    let card = modal("profile-dialog", 550.0, State::close_profile)
        .labelled_by("profile-dialog-heading")
        .child(label("Your background", 22.0, 680.0, INK).key("profile-dialog-heading"))
        .child(paragraph(
            "Add a résumé or a few work facts for tailored drafts. Everything here is optional.",
            13.0,
            SOFT,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(button_tx(
                    "import-resume",
                    "Import PDF",
                    false,
                    State::import_resume,
                ))
                .child(label(
                    "Résumé or LinkedIn PDF · read on this Mac",
                    11.0,
                    520.0,
                    SOFT,
                )),
        )
        .child(
            col()
                .gap(9.0)
                .w_full()
                .pr(6.0)
                .child(note_field(
                    "profile-resume",
                    "Résumé text",
                    &edit.resume,
                    "Paste plain text from your current résumé",
                    |s| &mut s.profile_editor.as_mut().unwrap().resume,
                ))
                .child(note_field(
                    "profile-facts",
                    "Work facts",
                    &edit.facts,
                    "What you did, where you did it, and one result",
                    |s| &mut s.profile_editor.as_mut().unwrap().facts,
                ))
                .child(field(
                    "profile-linkedin",
                    "LinkedIn reference",
                    &edit.linkedin,
                    "https://www.linkedin.com/in/your-name/",
                    |s| &mut s.profile_editor.as_mut().unwrap().linkedin,
                ))
                .child(paragraph(
                    "Reference only. ApplyDesk doesn’t open or share this link.",
                    11.0,
                    DIM,
                ))
                .child(rule())
                .child(label("Search preferences", 12.0, 630.0, INK))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(col().grow(1.0).min_w(0.0).child(field(
                            "profile-target",
                            "Target role",
                            &edit.target,
                            "e.g. Backend Engineer",
                            |s| &mut s.profile_editor.as_mut().unwrap().target,
                        )))
                        .child(col().grow(1.0).min_w(0.0).child(field(
                            "profile-location",
                            "Location",
                            &edit.location,
                            "e.g. Miami or U.S. remote",
                            |s| &mut s.profile_editor.as_mut().unwrap().location,
                        ))),
                )
                .child(modes)
                .scroll(ScrollSpec::default())
                .h((window_height - 290.0).clamp(220.0, 410.0)),
        )
        .children(
            (s.can_draft(Provider::ChatGpt) || s.can_draft(Provider::Claude)).then(|| {
                row()
                    .gap(7.0)
                    .flex_wrap()
                    .children(s.can_draft(Provider::ChatGpt).then(|| {
                        button("resume-chatgpt", "Review for ChatGPT", false, |s| {
                            s.review_resume(Provider::ChatGpt)
                        })
                    }))
                    .children(s.can_draft(Provider::Claude).then(|| {
                        button("resume-claude", "Review for Claude", false, |s| {
                            s.review_resume(Provider::Claude)
                        })
                    }))
            }),
        )
        .children(
            (s.error || s.pending.is_some() || s.notice.starts_with("Résumé prompt copied."))
                .then(|| paragraph(s.notice.clone(), 12.0, if s.error { ERROR } else { SOFT })),
        )
        .child(rule())
        .child(
            row()
                .w_full()
                .gap(7.0)
                .flex_wrap()
                .child(button_tx(
                    "copy-resume-prompt",
                    "Copy résumé prompt",
                    false,
                    State::copy_resume_prompt,
                ))
                .child(spacer())
                .child(button(
                    "close-profile",
                    "Cancel",
                    false,
                    State::close_profile,
                ))
                .child(button(
                    "save-profile",
                    "Save profile",
                    true,
                    State::save_profile,
                )),
        );
    Some(scrim("profile-scrim", card))
}

pub(super) fn outcomes(j: &Job) -> El {
    let mut first = row().gap(4.0).w_full();
    let mut second = row().gap(4.0).w_full();
    for (index, outcome) in Outcome::ALL.iter().copied().enumerate() {
        let choice = active_choice(
            format!("outcome-{}", outcome.label()),
            outcome.label(),
            j.outcome == outcome,
            move |s| s.choose_outcome(outcome),
        );
        if index < 3 {
            first = first.child(choice);
        } else {
            second = second.child(choice);
        }
    }
    col()
        .gap(6.0)
        .w_full()
        .child(label("Outcome", 12.0, 660.0, INK))
        .child(first)
        .child(second)
}

pub(super) fn outcome_badge(j: &Job) -> Option<El> {
    (j.outcome != Outcome::None).then(|| {
        paragraph(
            j.outcome.label(),
            10.5,
            match j.outcome {
                Outcome::Offer | Outcome::Accepted => MINT,
                Outcome::Rejected => ERROR,
                _ => SOFT,
            },
        )
    })
}
