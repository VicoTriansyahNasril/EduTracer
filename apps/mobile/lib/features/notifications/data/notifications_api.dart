import 'package:dio/dio.dart';

import 'notification_models.dart';

class NotificationsException implements Exception {
  const NotificationsException();
}

/// `/v1/notifications` and `/v1/devices` on the authenticated [Dio].
class NotificationsApi {
  NotificationsApi(this._dio);

  final Dio _dio;

  Future<NotificationPage> list({String? cursor}) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/notifications',
      queryParameters: {'cursor': ?cursor},
    );
    return NotificationPage.fromJson(res.data!);
  });

  Future<void> markRead(String id) =>
      _call(() => _dio.post<void>('/v1/notifications/$id/read'));

  Future<void> markAllRead() =>
      _call(() => _dio.post<void>('/v1/notifications/read-all'));

  /// Registers this device's push token for the signed-in user.
  Future<void> registerDevice(String token, String platform) => _call(
    () => _dio.post<void>(
      '/v1/devices',
      data: {'token': token, 'platform': platform},
    ),
  );

  Future<void> unregisterDevice(String token) => _call(
    () => _dio.post<void>('/v1/devices/unregister', data: {'token': token}),
  );

  Future<T> _call<T>(Future<T> Function() run) async {
    try {
      return await run();
    } on DioException {
      throw const NotificationsException();
    }
  }
}
