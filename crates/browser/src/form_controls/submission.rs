use std::fmt::{self, Write};

use addressing::{BrowserUrl, Origin, UrlDiagnostic, UrlFailure};
use core_types::RequestId;
use html::{
    Node,
    internal::{
        ControlValue, FormDataEntry, FormDataLimit, FormEnctype, FormMethod,
        FormSubmissionSettings, Id, SubmissionControl, SubmissionValue, construct_form_data,
        normalize_form_newlines,
    },
};

use net::CacheMode;

use super::FormControlIndex;
use crate::{input_state::DocumentInputState, page::DocumentAddressState, tab::NavigationError};

#[derive(Debug, PartialEq, Eq)]
pub enum ControlActivation {
    NoChange,
    StateChanged,
    Submit(Box<FormSubmissionAttempt>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct FormSubmissionAttempt {
    pub form: Id,
    pub submitter: Id,
    pub outcome: Result<NativeFormSubmission, FormSubmissionError>,
    pub handoff: FormSubmissionHandoff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormSubmissionHandoff {
    PreparationRejected,
    PostDeferred,
    NavigationRejected(NavigationError),
    SameDocument,
    Queued(RequestId),
}

#[derive(Debug, PartialEq, Eq)]
pub enum FormSubmissionError {
    DocumentUnavailable,
    InvalidControls(Vec<Id>),
    InvalidAction(UrlFailure),
    UnsupportedActionScheme,
    ActionCredentialsUnsupported,
    UnsupportedTarget,
    UnsupportedMethod,
    UnsupportedEncoding(FormEnctype),
    DataLimit(FormDataLimit),
}

/// Data prepared from one native activation, before fetch or document loading.
#[derive(Debug, PartialEq, Eq)]
pub struct NativeFormSubmission {
    pub entries: Vec<FormDataEntry>,
    pub request: NativeFormRequest,
    pub initiator_url: BrowserUrl,
    pub requesting_origin: Origin,
    pub action_diagnostics: Vec<UrlDiagnostic>,
}

#[derive(PartialEq, Eq)]
pub enum NativeFormRequest {
    Get { url: BrowserUrl },
    PostUrlEncoded { url: BrowserUrl, body: String },
}

impl NativeFormRequest {
    pub fn url(&self) -> &BrowserUrl {
        match self {
            Self::Get { url } | Self::PostUrlEncoded { url, .. } => url,
        }
    }

    /// Cache policy for the eventual document-load handoff.
    pub fn cache_mode(&self) -> CacheMode {
        match self {
            Self::Get { .. } => CacheMode::Default,
            Self::PostUrlEncoded { .. } => CacheMode::NoStore,
        }
    }

    pub fn content_type(&self) -> Option<&'static str> {
        match self {
            Self::Get { .. } => None,
            Self::PostUrlEncoded { .. } => Some("application/x-www-form-urlencoded"),
        }
    }
}

impl fmt::Debug for NativeFormRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Get { url } => formatter.debug_struct("Get").field("url", url).finish(),
            Self::PostUrlEncoded { url, .. } => formatter
                .debug_struct("PostUrlEncoded")
                .field("url", url)
                .finish_non_exhaustive(),
        }
    }
}

impl FormSubmissionAttempt {
    /// Internal regression output. Authored names, values, URL contents and
    /// the encoded payload stay redacted.
    pub fn debug_snapshot(&self, max_rows: usize) -> String {
        let mut snapshot = format!(
            "FormSubmission {{ form={} submitter={}\n",
            self.form.0, self.submitter.0,
        );
        match &self.outcome {
            Ok(submission) => {
                let entries = &submission.entries;
                writeln!(
                    snapshot,
                    "    request={:?} cache_mode={} entries={} action_diagnostics={}",
                    submission.request,
                    submission.request.cache_mode().as_str(),
                    entries.len(),
                    submission.action_diagnostics.len(),
                )
                .expect("writing to String");
                for entry in entries.iter().take(max_rows) {
                    writeln!(snapshot, "    entry source={}", entry.source.0)
                        .expect("writing to String");
                }
                if entries.len() > max_rows {
                    writeln!(snapshot, "    omitted={}", entries.len() - max_rows)
                        .expect("writing to String");
                }
            }
            Err(FormSubmissionError::InvalidControls(controls)) => {
                writeln!(
                    snapshot,
                    "    blocked=InvalidControls total={}",
                    controls.len()
                )
                .expect("writing to String");
                for control in controls.iter().take(max_rows) {
                    writeln!(snapshot, "    invalid control={}", control.0)
                        .expect("writing to String");
                }
                if controls.len() > max_rows {
                    writeln!(snapshot, "    omitted={}", controls.len() - max_rows)
                        .expect("writing to String");
                }
            }
            Err(FormSubmissionError::InvalidAction(failure)) => {
                writeln!(snapshot, "    blocked=InvalidAction({:?})", failure.kind)
                    .expect("writing to String");
            }
            Err(error) => {
                writeln!(snapshot, "    blocked={error:?}").expect("writing to String");
            }
        }
        writeln!(snapshot, "    handoff={:?}", self.handoff).expect("writing to String");
        snapshot.push('}');
        snapshot
    }
}

impl FormControlIndex {
    pub(crate) fn prepare_submission(
        &self,
        root: &Node,
        addresses: &DocumentAddressState,
        input: &DocumentInputState,
        form: Id,
        submitter: Id,
    ) -> Result<NativeFormSubmission, FormSubmissionError> {
        use FormSubmissionError::*;

        let settings =
            FormSubmissionSettings::from_tree(root, form, submitter).ok_or(DocumentUnavailable)?;
        if !settings.skip_validation {
            let invalid = self.evaluate_validity(input).take_invalid_controls(form);
            if !invalid.is_empty() {
                return Err(InvalidControls(invalid));
            }
        }
        let post = match settings.method {
            FormMethod::Get => false,
            FormMethod::Post => true,
            FormMethod::Dialog => return Err(UnsupportedMethod),
        };
        let action = addresses
            .resolve_form_action(settings.action)
            .map_err(InvalidAction)?;
        if !matches!(action.url.scheme(), "http" | "https") {
            return Err(UnsupportedActionScheme);
        }
        if !action.url.username().is_empty() || action.url.password().is_some() {
            return Err(ActionCredentialsUnsupported);
        }
        if !settings.same_context {
            return Err(UnsupportedTarget);
        }
        if post && settings.enctype != FormEnctype::UrlEncoded {
            return Err(UnsupportedEncoding(settings.enctype));
        }

        let entries = construct_form_data(root, form, submitter, |id| {
            let indexed = self.by_id.get(&id)?;
            let control = &self.controls[indexed.position];
            let store = &input.input_values;
            let live = match control.value {
                ControlValue::Editable { .. } => {
                    SubmissionValue::Editable(store.get(id).unwrap_or_default())
                }
                ControlValue::DefaultOn { .. } => SubmissionValue::Checked(store.is_checked(id)),
                ControlValue::Option {
                    select, selected, ..
                } => SubmissionValue::Selected(input.option_selected(id, select, selected)),
                _ => SubmissionValue::Other,
            };
            Some(SubmissionControl {
                control,
                owner: indexed.owner,
                live,
            })
        })
        .map_err(DataLimit)?;

        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        for entry in &entries {
            serializer.append_pair(
                &normalize_form_newlines(&entry.name),
                &normalize_form_newlines(&entry.value),
            );
        }
        let encoded = serializer.finish();
        let request = if post {
            NativeFormRequest::PostUrlEncoded {
                url: action.url,
                body: encoded,
            }
        } else {
            NativeFormRequest::Get {
                url: action.url.with_query(&encoded),
            }
        };
        Ok(NativeFormSubmission {
            entries,
            request,
            initiator_url: addresses.document_url().clone(),
            requesting_origin: addresses.document_origin().clone(),
            action_diagnostics: action.diagnostics,
        })
    }
}
