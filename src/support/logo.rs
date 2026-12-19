use laravel::http::UploadedFile;
use laravel::storage;

/// Where the browser finds a stored logo, on the public disk.
pub fn url(path: Option<&str>) -> Option<String> {
    path.filter(|path| !path.is_empty())
        .map(|path| format!("/storage/{}", path.trim_start_matches('/')))
}

pub async fn store(logo: Option<UploadedFile>, directory: &str) -> laravel::Result<Option<String>> {
    match logo {
        Some(logo) => Ok(Some(logo.store(directory).disk("public").await?)),
        None => Ok(None),
    }
}

/// Stores a new logo in place of `current`, or keeps `current` when none was sent.
pub async fn replace(
    logo: Option<UploadedFile>,
    directory: &str,
    current: Option<String>,
) -> laravel::Result<Option<String>> {
    let Some(logo) = logo else {
        return Ok(current);
    };

    let path = logo.store(directory).disk("public").await?;

    if let Some(current) = current.filter(|current| !current.is_empty()) {
        storage::disk("public")?.delete(&current).await?;
    }

    Ok(Some(path))
}
