use serde::{Deserialize, Deserializer, Serialize};
use sim_ai::{
    OpenAiCompatibleAllocator, ProviderApiKey, ProviderEndpoint, validate_provider_model,
};

#[derive(Clone, Default)]
pub(super) struct ProviderConfig {
    endpoint: Option<ProviderEndpoint>,
    model: String,
    key: Option<ProviderApiKey>,
}

#[derive(Serialize)]
pub(super) struct ProviderStatus<'a> {
    base_url: &'a str,
    model: &'a str,
    has_api_key: bool,
    configured: bool,
}

#[derive(Deserialize)]
pub(super) struct ProviderUpdate {
    base_url: String,
    model: String,
    #[serde(default, deserialize_with = "read_key")]
    api_key: Option<Option<String>>,
}

fn read_key<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(input).map(Some)
}

impl ProviderConfig {
    pub(super) fn status(&self) -> ProviderStatus<'_> {
        ProviderStatus {
            base_url: self
                .endpoint
                .as_ref()
                .map_or("", ProviderEndpoint::base_url),
            model: &self.model,
            has_api_key: self.key.is_some(),
            configured: self.endpoint.is_some() && !self.model.is_empty(),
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
        let same_endpoint = self.endpoint.as_ref().map(ProviderEndpoint::base_url)
            == endpoint.as_ref().map(ProviderEndpoint::base_url);
        let key = match change.api_key {
            Some(None) => None,
            Some(Some(key)) if !key.trim().is_empty() => Some(ProviderApiKey::parse(key.trim())?),
            _ if same_endpoint => self.key.clone(),
            _ => None,
        };
        *self = Self {
            endpoint,
            model: model.to_owned(),
            key,
        };
        Ok(())
    }

    pub(super) fn allocator(
        self,
        requested_model: Option<String>,
    ) -> Result<OpenAiCompatibleAllocator, String> {
        let endpoint = self
            .endpoint
            .ok_or("Configure the model provider Base URL first")?;
        let model = requested_model.unwrap_or(self.model);
        if model.is_empty() {
            return Err("Configure the model ID first".into());
        }
        OpenAiCompatibleAllocator::new(endpoint, model, self.key).map_err(|error| error.to_string())
    }
}
