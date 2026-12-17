import 'package:dio/dio.dart';

import 'auth_models.dart';

/// Calls the `/v1/auth/*` and `/v1/me` endpoints.
///
/// Uses a Dio *without* the auth interceptor so token refresh can never
/// recurse; callers pass the access token explicitly where needed.
class AuthApi {
  AuthApi(this._dio);

  final Dio _dio;

  Future<Session> login(String email, String password) =>
      _session('/v1/auth/login', {'email': email, 'password': password});

  Future<Session> refresh(String refreshToken) =>
      _session('/v1/auth/refresh', {'refresh_token': refreshToken});

  Future<Session> switchSchool(
    String accessToken,
    String schoolId,
    String refreshToken,
  ) => _session('/v1/auth/switch-school', {
    'school_id': schoolId,
    'refresh_token': refreshToken,
  }, accessToken: accessToken);

  Future<void> logout(String refreshToken) => _guard(
    () => _dio.post<Object?>(
      '/v1/auth/logout',
      data: {'refresh_token': refreshToken},
    ),
  );

  Future<Me> me(String accessToken) async {
    final res = await _guard(
      () => _dio.get<Map<String, Object?>>(
        '/v1/me',
        options: _bearer(accessToken),
      ),
    );
    return Me.fromJson(res.data!);
  }

  Future<Session> _session(
    String path,
    Map<String, Object?> body, {
    String? accessToken,
  }) async {
    final res = await _guard(
      () => _dio.post<Map<String, Object?>>(
        path,
        data: body,
        options: accessToken == null ? null : _bearer(accessToken),
      ),
    );
    return Session.fromJson(res.data!);
  }

  Options _bearer(String token) =>
      Options(headers: {'Authorization': 'Bearer $token'});

  Future<T> _guard<T>(Future<T> Function() call) async {
    try {
      return await call();
    } on DioException catch (e) {
      throw AuthException(failureFrom(e));
    }
  }
}

/// Maps a Dio error to an [AuthFailure] using the RFC 9457 problem type.
AuthFailure failureFrom(DioException e) {
  final response = e.response;
  if (response == null) {
    return switch (e.type) {
      DioExceptionType.connectionError ||
      DioExceptionType.connectionTimeout ||
      DioExceptionType.receiveTimeout ||
      DioExceptionType.sendTimeout => AuthFailure.network,
      _ => AuthFailure.unknown,
    };
  }
  final data = response.data;
  final type = data is Map ? data['type'] : null;
  final slug = type is String ? type.split('/').last : null;
  return switch (slug) {
    'invalid-credentials' => AuthFailure.invalidCredentials,
    'account-disabled' => AuthFailure.accountDisabled,
    'no-active-membership' => AuthFailure.noActiveMembership,
    'too-many-requests' => AuthFailure.tooManyAttempts,
    'invalid-refresh-token' || 'invalid-token' => AuthFailure.sessionInvalid,
    _ => AuthFailure.unknown,
  };
}
