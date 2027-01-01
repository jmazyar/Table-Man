use super::*;

fn base() -> String {
    std::env::var("SUMUP_API_BASE").unwrap_or_else(|_| "https://api.sumup.com".into()).trim_end_matches('/').to_string()
}

/// Calls SumUp with a JSON body, or without one. `Ok(None)` is a "not found" answer.
pub(crate) async fn call(key: &str, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Option<Value>, ApiError> {
    let mut request = client().request(method, format!("{}{path}", base())).bearer_auth(key);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request
        .send()
        .await
        .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, format!("Cannot reach SumUp. Check this computer's internet connection. ({e})")))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(ApiError::new(StatusCode::BAD_GATEWAY, format!("SumUp: {}", message(&body))));
    }
    Ok(Some(body))
}

/// SumUp's explanation in an error answer, which comes in a few shapes.
fn message(body: &Value) -> String {
    let errors = &body["errors"];
    [&body["message"], &body["detail"], &errors["detail"], &body["error_message"]]
        .iter()
        .find_map(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| errors.as_object().and_then(|e| e.iter().next()).map(|(field, problem)| format!("{field} {}", problem[0].as_str().unwrap_or("is invalid"))))
        .unwrap_or_else(|| "the request was refused".into())
}

/// Checks that the key works for this merchant's card readers.
pub async fn check_key(key: &str, merchant: &str) -> Result<(), ApiError> {
    match call(key, reqwest::Method::GET, &format!("/v0.1/merchants/{merchant}/readers"), None).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(bad("SumUp does not know this merchant code. Check it in your SumUp profile.")),
        Err(error) => Err(bad(format!("This key does not work for card readers. {}", error.detail))),
    }
}
