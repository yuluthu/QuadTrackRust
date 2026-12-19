use laravel::broadcast::Channels;

// Game updates go out on public channels (events.{id} and board), which need no authorization...
pub fn routes(_channel: &mut Channels) {}
