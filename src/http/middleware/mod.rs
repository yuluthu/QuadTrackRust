mod handle_inertia_requests;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use handle_inertia_requests::HandleInertiaRequests;

/// The root view's theme, font and text size, from cookies the settings pages set in the browser.
#[middleware]
pub async fn handle_appearance(request: Request, next: Next) -> Response {
    let appearance = request
        .cookie("appearance")
        .filter(|value| ["light", "dark"].contains(&value.as_str()));
    let font = request.cookie("font").filter(|value| value == "opendyslexic");
    let text_size = request
        .cookie("text_size")
        .filter(|value| ["large", "larger"].contains(&value.as_str()));

    laravel::view::share("appearance", appearance.unwrap_or_else(|| "system".into()));
    laravel::view::share("font", font.unwrap_or_else(|| "default".into()));
    laravel::view::share("textSize", text_size.unwrap_or_else(|| "default".into()));

    next.run(request).await
}
