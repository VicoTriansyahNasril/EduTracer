/// Source of this device's push (FCM) registration token.
///
/// Firebase is not configured yet (needs `google-services.json` /
/// `GoogleService-Info.plist` from the school's Firebase project), so the app
/// uses [NoopPushTokenSource]. A `firebase_messaging` implementation plugs in
/// here; registration with the API (`NotificationsApi.registerDevice`) is
/// already wired.
abstract interface class PushTokenSource {
  /// `android` / `ios`, as accepted by `POST /v1/devices`.
  String get platform;

  /// The current token, or null when push is unavailable.
  Future<String?> token();
}

class NoopPushTokenSource implements PushTokenSource {
  const NoopPushTokenSource();

  @override
  String get platform => 'android';

  @override
  Future<String?> token() async => null;
}
