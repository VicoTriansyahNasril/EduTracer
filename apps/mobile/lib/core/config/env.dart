/// Compile-time configuration passed with `--dart-define`.
///
/// `just dev-mobile` sets API_BASE_URL. On the Android emulator the host
/// machine is reachable at 10.0.2.2, which is the default here.
abstract final class Env {
  static const apiBaseUrl = String.fromEnvironment(
    'API_BASE_URL',
    defaultValue: 'http://10.0.2.2:8100',
  );
}
