//! Bounded model discovery for the currently authorized native runtime.
//! No inference, account reassignment, hidden models, or fallback guesses.
use crate::{
    app_server_command, initialize, run_server, scoped_home, transport::Transport, ProbeError,
    TIMEOUT,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::HashSet, io::Write, path::Path};

const PAGE_LIMIT: usize = 20;
const MAX_PAGES: usize = 5;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasoningOption {
    pub reasoning_effort: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub id: String,
    pub model: String,
    pub display_name: String,
    #[serde(default, skip_serializing)]
    hidden: bool,
    pub default_reasoning_effort: String,
    pub supported_reasoning_efforts: Vec<ReasoningOption>,
    #[serde(default)]
    pub input_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    data: Vec<ModelOption>,
    next_cursor: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalog {
    pub models: Vec<ModelOption>,
    pub complete: bool,
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn valid(model: &ModelOption) -> bool {
    let mut efforts = HashSet::new();
    identifier(&model.id)
        && identifier(&model.model)
        && !model.display_name.trim().is_empty()
        && model.display_name.len() <= 256
        && !model.display_name.chars().any(char::is_control)
        && model.supported_reasoning_efforts.len() <= 16
        && model.supported_reasoning_efforts.iter().all(|effort| {
            identifier(&effort.reasoning_effort)
                && effort.description.len() <= 2048
                && efforts.insert(effort.reasoning_effort.as_str())
        })
        && efforts.contains(model.default_reasoning_effort.as_str())
        && model
            .input_modalities
            .as_ref()
            .is_none_or(|modes| modes.len() <= 16 && modes.iter().all(|mode| identifier(mode)))
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    pub model: String,
    pub effort: String,
}

impl ModelChoice {
    pub(super) fn validate(&self, catalog: &ModelCatalog, image: bool) -> Result<(), ProbeError> {
        if !identifier(&self.model) || !identifier(&self.effort) {
            return Err(ProbeError::ModelUnavailable);
        }
        let model = catalog
            .models
            .iter()
            .find(|row| row.model == self.model)
            .ok_or(ProbeError::ModelUnavailable)?;
        if !model
            .supported_reasoning_efforts
            .iter()
            .any(|option| option.reasoning_effort == self.effort)
            || model.input_modalities.as_ref().is_some_and(|modes| {
                !modes.iter().any(|mode| mode == "text")
                    || (image && !modes.iter().any(|mode| mode == "image"))
            })
        {
            return Err(ProbeError::ModelUnavailable);
        }
        Ok(())
    }
}

pub(super) fn read_catalog(
    transport: &mut Transport<impl Write>,
) -> Result<ModelCatalog, ProbeError> {
    let mut models = Vec::new();
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut cursors = HashSet::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        // Explicit provider matches the existing thread policy; a version
        // rejecting this parameter must fail, not list another provider.
        let mut params =
            json!({"limit": PAGE_LIMIT, "includeHidden": false, "modelProvider":"openai"});
        if let Some(cursor) = &cursor {
            params["cursor"] = json!(cursor);
        }
        let page: Page = transport.request("model/list", params, TIMEOUT)?;
        if page.data.len() > PAGE_LIMIT {
            return Err(ProbeError::Protocol);
        }
        for model in page.data {
            if model.hidden {
                continue;
            }
            if !valid(&model) || !ids.insert(model.id.clone()) || !names.insert(model.model.clone())
            {
                return Err(ProbeError::Protocol);
            }
            models.push(model);
        }
        let Some(next) = page.next_cursor else {
            return Ok(ModelCatalog {
                models,
                complete: true,
            });
        };
        if next.is_empty() || next.len() > 4096 || !cursors.insert(next.clone()) {
            return Err(ProbeError::Protocol);
        }
        cursor = Some(next);
    }
    Ok(ModelCatalog {
        models,
        complete: false,
    })
}

pub fn list_project_models(
    executable: &Path,
    home: &Path,
    project: &Path,
) -> Result<ModelCatalog, ProbeError> {
    let home = scoped_home(home, project)?;
    let mut command = app_server_command(executable, &home, "cli_auth_credentials_store=\"file\"")?;
    command.args(["-c", "features.hooks=false"]);
    run_server(command, |transport| {
        initialize(transport, &home)?;
        read_catalog(transport)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Frame;
    use std::sync::mpsc;

    fn model(name: &str) -> serde_json::Value {
        json!({"id":name,"model":name,"displayName":name,"hidden":false,
          "defaultReasoningEffort":"medium","supportedReasoningEfforts":[{"reasoningEffort":"medium"}],
          "inputModalities":["text","image"],"isDefault":true})
    }
    fn exchange(
        pages: Vec<serde_json::Value>,
    ) -> (Result<ModelCatalog, ProbeError>, Vec<serde_json::Value>) {
        let (sender, receiver) = mpsc::channel();
        for (index, page) in pages.into_iter().enumerate() {
            sender
                .send(Ok(Frame::Result((index + 1) as u64, page)))
                .unwrap();
        }
        drop(sender);
        let mut output = Vec::new();
        let mut transport = Transport::new(&mut output, receiver);
        let result = read_catalog(&mut transport);
        drop(transport);
        let sent = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        (result, sent)
    }
    #[test]
    fn lists_visible_models_across_pages_for_openai() {
        let mut hidden = model("hidden");
        hidden["hidden"] = json!(true);
        let (result, sent) = exchange(vec![
            json!({"data":[model("a"),hidden],"nextCursor":"page2"}),
            json!({"data":[model("b")],"nextCursor":null}),
        ]);
        let list = result.unwrap();
        assert!(list.complete);
        assert_eq!(
            list.models
                .iter()
                .map(|m| m.model.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(sent[0]["method"], "model/list");
        assert_eq!(sent[0]["params"]["modelProvider"], "openai");
        assert_eq!(sent[0]["params"]["includeHidden"], false);
        assert_eq!(sent[1]["params"]["cursor"], "page2");
    }
    #[test]
    fn rejects_invalid_default_and_duplicate_identity() {
        let mut bad = model("a");
        bad["defaultReasoningEffort"] = json!("unsupported");
        for rows in [vec![bad], vec![model("a"), model("a")]] {
            let (result, _) = exchange(vec![json!({"data":rows,"nextCursor":null})]);
            assert!(matches!(result, Err(ProbeError::Protocol)));
        }
    }
    #[test]
    fn selection_requires_listed_model_effort_and_input_capability() {
        let mut row = model("a");
        row["inputModalities"] = json!(["text"]);
        let (result, _) = exchange(vec![json!({"data":[row],"nextCursor":null})]);
        let catalog = result.unwrap();
        let choice = ModelChoice {
            model: "a".into(),
            effort: "medium".into(),
        };
        assert_eq!(choice.validate(&catalog, false), Ok(()));
        assert_eq!(
            choice.validate(&catalog, true),
            Err(ProbeError::ModelUnavailable)
        );
        assert_eq!(
            ModelChoice {
                effort: "high".into(),
                ..choice.clone()
            }
            .validate(&catalog, false),
            Err(ProbeError::ModelUnavailable)
        );
        assert_eq!(
            ModelChoice {
                model: "unknown".into(),
                ..choice
            }
            .validate(&catalog, false),
            Err(ProbeError::ModelUnavailable)
        );
    }
    #[test]
    fn rejects_repeated_cursor() {
        let (result, _) = exchange(vec![
            json!({"data":[],"nextCursor":"same"}),
            json!({"data":[],"nextCursor":"same"}),
        ]);
        assert!(matches!(result, Err(ProbeError::Protocol)));
    }
    #[test]
    fn bounded_pagination_marks_partial_result() {
        let pages = (0..MAX_PAGES)
            .map(
                |i| json!({"data":[model(&format!("model-{i}"))],"nextCursor":format!("page-{i}")}),
            )
            .collect();
        let (result, sent) = exchange(pages);
        assert!(!result.unwrap().complete);
        assert_eq!(sent.len(), MAX_PAGES);
    }
}
