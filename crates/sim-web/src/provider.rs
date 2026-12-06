use serde::{Deserialize, Deserializer, Serialize};
use sim_ai::{
    OpenAiCompatibleAllocator, ProviderApiKey, ProviderEndpoint, validate_provider_model,
};
use std::collections::BTreeSet;

#[derive(Clone, Default)]
pub(super) struct ProviderConfig {
    profiles: Vec<ProviderProfile>,
    active_id: Option<String>,
    next_seq: u64,
}

#[derive(Clone)]
struct ProviderProfile {
    id: String,
    name: String,
    endpoint: Option<ProviderEndpoint>,
    model: String,
    key: Option<ProviderApiKey>,
    models: Vec<String>,
}

impl ProviderProfile {
    fn configured(&self) -> bool {
        self.endpoint.is_some() && !self.model.is_empty()
    }

    fn status(&self) -> ProviderProfileStatus<'_> {
        ProviderProfileStatus {
            id: &self.id,
            name: &self.name,
            base_url: self
                .endpoint
                .as_ref()
                .map_or("", ProviderEndpoint::base_url),
            model: &self.model,
            has_api_key: self.key.is_some(),
            configured: self.configured(),
            models: &self.models,
        }
    }
}

#[derive(Serialize)]
pub(super) struct ProviderProfileStatus<'a> {
    id: &'a str,
    name: &'a str,
    base_url: &'a str,
    model: &'a str,
    has_api_key: bool,
    configured: bool,
    models: &'a [String],
}

#[derive(Serialize)]
pub(super) struct ProviderStatus<'a> {
    base_url: &'a str,
    model: &'a str,
    has_api_key: bool,
    configured: bool,
    active_id: Option<&'a str>,
    profiles: Vec<ProviderProfileStatus<'a>>,
}

#[derive(Deserialize)]
pub(super) struct ProviderUpdate {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    base_url: String,
    model: String,
    #[serde(default, deserialize_with = "read_key")]
    api_key: Option<Option<String>>,
    #[serde(default)]
    models: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub(super) struct ProviderIdRequest {
    pub id: String,
}

#[derive(Deserialize)]
pub(super) struct ProviderModelsRequest {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default, deserialize_with = "read_key")]
    pub api_key: Option<Option<String>>,
}

fn read_key<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(input).map(Some)
}

fn sanitize_models(models: Vec<String>) -> Vec<String> {
    let mut unique = BTreeSet::new();
    for raw in models {
        let id = raw.trim();
        if validate_provider_model(id).is_ok() {
            unique.insert(id.to_owned());
            if unique.len() >= 500 {
                break;
            }
        }
    }
    unique.into_iter().collect()
}

fn default_profile_name(
    name: Option<&str>,
    endpoint: Option<&ProviderEndpoint>,
) -> Result<String, &'static str> {
    if let Some(raw) = name {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if trimmed.chars().count() > 64 || trimmed.chars().any(char::is_control) {
                return Err("Provider name must be 1 to 64 printable characters");
            }
            return Ok(trimmed.to_owned());
        }
    }
    if let Some(endpoint) = endpoint
        && let Some(host) = endpoint
            .base_url()
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split(['/', ':']).next())
            .filter(|host| !host.is_empty())
    {
        return Ok(host.to_owned());
    }
    Ok("未命名接口".to_owned())
}

impl ProviderConfig {
    fn active_profile(&self) -> Option<&ProviderProfile> {
        let active = self.active_id.as_deref()?;
        self.profiles.iter().find(|profile| profile.id == active)
    }

    pub(super) fn status(&self) -> ProviderStatus<'_> {
        let active = self.active_profile();
        ProviderStatus {
            base_url: active
                .and_then(|profile| profile.endpoint.as_ref())
                .map_or("", ProviderEndpoint::base_url),
            model: active.map_or("", |profile| profile.model.as_str()),
            has_api_key: active.is_some_and(|profile| profile.key.is_some()),
            configured: active.is_some_and(ProviderProfile::configured),
            active_id: active.map(|profile| profile.id.as_str()),
            profiles: self.profiles.iter().map(ProviderProfile::status).collect(),
        }
    }

    pub(super) fn update(&mut self, change: ProviderUpdate) -> Result<(), &'static str> {
        let base_url = change.base_url.trim();
        let endpoint = if base_url.is_empty() {
            None
        } else {
            Some(ProviderEndpoint::parse(base_url)?)
        };
        let model = change.model.trim();
        if !model.is_empty() {
            validate_provider_model(model)?;
        }
        let name = default_profile_name(change.name.as_deref(), endpoint.as_ref())?;
        let existing_index = match change.id.as_deref() {
            Some(id) => Some(
                self.profiles
                    .iter()
                    .position(|profile| profile.id == id)
                    .ok_or("Provider profile not found")?,
            ),
            None => None,
        };
        let existing = existing_index.map(|index| &self.profiles[index]);
        let same_endpoint = existing.is_some_and(|profile| {
            profile.endpoint.as_ref().map(ProviderEndpoint::base_url)
                == endpoint.as_ref().map(ProviderEndpoint::base_url)
        });
        let key = match change.api_key {
            Some(None) => None,
            Some(Some(key)) if !key.trim().is_empty() => Some(ProviderApiKey::parse(key.trim())?),
            _ if same_endpoint => existing.and_then(|profile| profile.key.clone()),
            _ => None,
        };
        let models = match change.models {
            Some(models) => sanitize_models(models),
            None if same_endpoint => existing.map(|profile| profile.models.clone()).unwrap_or_default(),
            None => Vec::new(),
        };

        if let Some(index) = existing_index {
            let id = self.profiles[index].id.clone();
            self.profiles[index] = ProviderProfile {
                id: id.clone(),
                name,
                endpoint,
                model: model.to_owned(),
                key,
                models,
            };
            self.active_id = Some(id);
        } else {
            self.next_seq += 1;
            let id = format!("provider-{:04}", self.next_seq);
            self.profiles.push(ProviderProfile {
                id: id.clone(),
                name,
                endpoint,
                model: model.to_owned(),
                key,
                models,
            });
            self.active_id = Some(id);
        }
        Ok(())
    }

    pub(super) fn select(&mut self, id: &str) -> Result<(), &'static str> {
        if !self.profiles.iter().any(|profile| profile.id == id) {
            return Err("Provider profile not found");
        }
        self.active_id = Some(id.to_owned());
        Ok(())
    }

    pub(super) fn delete(&mut self, id: &str) -> Result<(), &'static str> {
        let index = self
            .profiles
            .iter()
            .position(|profile| profile.id == id)
            .ok_or("Provider profile not found")?;
        self.profiles.remove(index);
        if self.active_id.as_deref() == Some(id) {
            self.active_id = self.profiles.first().map(|profile| profile.id.clone());
        }
        Ok(())
    }

    pub(super) fn resolve_models_target(
        &self,
        req: &ProviderModelsRequest,
    ) -> Result<(ProviderEndpoint, Option<ProviderApiKey>, Option<String>), &'static str> {
        let target_profile = match req.id.as_deref() {
            Some(id) => self.profiles.iter().find(|profile| profile.id == id),
            None => self.active_profile(),
        };
        let endpoint = if let Some(raw_url) = req.base_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            ProviderEndpoint::parse(raw_url)?
        } else {
            target_profile
                .and_then(|profile| profile.endpoint.clone())
                .ok_or("Configure the model provider Base URL first")?
        };
        let same_profile_endpoint = target_profile
            .and_then(|profile| profile.endpoint.as_ref())
            .is_some_and(|saved| saved.base_url() == endpoint.base_url());
        let key = match &req.api_key {
            Some(None) => None,
            Some(Some(raw)) if !raw.trim().is_empty() => Some(ProviderApiKey::parse(raw.trim())?),
            _ if same_profile_endpoint => target_profile.and_then(|profile| profile.key.clone()),
            _ => None,
        };
        let matched_id = if same_profile_endpoint {
            target_profile.map(|profile| profile.id.clone())
        } else {
            None
        };
        Ok((endpoint, key, matched_id))
    }

    pub(super) fn cache_models(&mut self, id: &str, base_url: &str, models: Vec<String>) {
        if let Some(profile) = self.profiles.iter_mut().find(|profile| profile.id == id)
            && profile
                .endpoint
                .as_ref()
                .is_some_and(|endpoint| endpoint.base_url() == base_url)
        {
            profile.models = sanitize_models(models);
        }
    }

    pub(super) fn allocator_for(
        &self,
        profile_id: Option<&str>,
        requested_model: Option<String>,
    ) -> Result<OpenAiCompatibleAllocator, String> {
        let profile = match profile_id.map(str::trim).filter(|id| !id.is_empty()) {
            Some(id) => self
                .profiles
                .iter()
                .find(|profile| profile.id == id)
                .ok_or("Provider profile not found")?,
            None => self
                .active_profile()
                .ok_or("Configure the model provider Base URL first")?,
        };
        let endpoint = profile
            .endpoint
            .clone()
            .ok_or("Configure the model provider Base URL first")?;
        let model = requested_model
            .map(|raw| raw.trim().to_owned())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| profile.model.clone());
        if model.is_empty() {
            return Err("Configure the model ID first".into());
        }
        OpenAiCompatibleAllocator::new(endpoint, model, profile.key.clone())
            .map_err(|error| error.to_string())
    }

    pub(super) fn allocator(
        self,
        requested_model: Option<String>,
    ) -> Result<OpenAiCompatibleAllocator, String> {
        self.allocator_for(None, requested_model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_multiple_profiles_switching_and_key_preservation() {
        let mut config = ProviderConfig::default();
        config
            .update(ProviderUpdate {
                id: None,
                name: Some("DeepSeek".into()),
                base_url: "https://api.deepseek.com/v1".into(),
                model: "deepseek-chat".into(),
                api_key: Some(Some("sk-ds-123".into())),
                models: Some(vec!["deepseek-chat".into(), "deepseek-reasoner".into()]),
            })
            .unwrap();
        config
            .update(ProviderUpdate {
                id: None,
                name: Some("Local Ollama".into()),
                base_url: "http://127.0.0.1:11434/v1".into(),
                model: "qwen2.5:14b".into(),
                api_key: None,
                models: None,
            })
            .unwrap();

        let status = config.status();
        assert_eq!(status.profiles.len(), 2);
        assert_eq!(status.active_id, Some("provider-0002"));
        assert_eq!(status.model, "qwen2.5:14b");
        assert!(!status.has_api_key);

        config.select("provider-0001").unwrap();
        let status = config.status();
        assert_eq!(status.active_id, Some("provider-0001"));
        assert_eq!(status.model, "deepseek-chat");
        assert!(status.has_api_key);
        assert_eq!(status.profiles[0].models.len(), 2);

        // Updating model on the same endpoint preserves the stored key and cached models.
        config
            .update(ProviderUpdate {
                id: Some("provider-0001".into()),
                name: Some("DeepSeek Reasoner".into()),
                base_url: "https://api.deepseek.com/v1".into(),
                model: "deepseek-reasoner".into(),
                api_key: None,
                models: None,
            })
            .unwrap();
        let status = config.status();
        assert!(status.has_api_key);
        assert_eq!(status.model, "deepseek-reasoner");
        assert_eq!(status.profiles[0].models.len(), 2);

        // Clearing the key drops it while keeping the profile.
        config
            .update(ProviderUpdate {
                id: Some("provider-0001".into()),
                name: Some("DeepSeek Reasoner".into()),
                base_url: "https://api.deepseek.com/v1".into(),
                model: "deepseek-reasoner".into(),
                api_key: Some(None),
                models: None,
            })
            .unwrap();
        assert!(!config.status().has_api_key);

        // Deleting the active profile falls back to the remaining profile.
        config.delete("provider-0001").unwrap();
        let status = config.status();
        assert_eq!(status.profiles.len(), 1);
        assert_eq!(status.active_id, Some("provider-0002"));
    }

    #[test]
    fn resolve_models_target_reuses_saved_key_only_when_endpoint_matches() {
        let mut config = ProviderConfig::default();
        config
            .update(ProviderUpdate {
                id: None,
                name: Some("Primary".into()),
                base_url: "https://api.example.com/v1".into(),
                model: "gpt-4o".into(),
                api_key: Some(Some("sk-secret".into())),
                models: None,
            })
            .unwrap();

        let (ep, key, matched_id) = config
            .resolve_models_target(&ProviderModelsRequest {
                id: Some("provider-0001".into()),
                base_url: Some("https://api.example.com/v1".into()),
                api_key: None,
            })
            .unwrap();
        assert_eq!(ep.base_url(), "https://api.example.com/v1");
        assert!(key.is_some());
        assert_eq!(matched_id.as_deref(), Some("provider-0001"));

        // Different base URL must NOT leak the saved key from provider-0001.
        let (ep, key, matched_id) = config
            .resolve_models_target(&ProviderModelsRequest {
                id: Some("provider-0001".into()),
                base_url: Some("https://other.example.com/v1".into()),
                api_key: None,
            })
            .unwrap();
        assert_eq!(ep.base_url(), "https://other.example.com/v1");
        assert!(key.is_none());
        assert!(matched_id.is_none());
    }
}
