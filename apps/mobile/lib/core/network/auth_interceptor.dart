import 'package:dio/dio.dart';

import '../../features/auth/data/auth_models.dart';
import '../../features/auth/data/token_store.dart';

/// Attaches the access token and transparently refreshes it on 401.
///
/// Error handling is queued, so when several requests fail at once the
/// first one refreshes and the rest see the new token and simply retry:
/// one refresh per expiry. Retries go through [retryDio] (no interceptors),
/// which avoids re-entering this queue.
class AuthInterceptor extends QueuedInterceptor {
  AuthInterceptor({
    required this._store,
    required this._refresh,
    required this._onSessionExpired,
    required this._retryDio,
  });

  final TokenStore _store;
  final Future<Session> Function(String refreshToken) _refresh;
  final void Function() _onSessionExpired;
  final Dio _retryDio;

  static bool _isAuthPath(RequestOptions o) => o.path.startsWith('/v1/auth/');

  @override
  Future<void> onRequest(
    RequestOptions options,
    RequestInterceptorHandler handler,
  ) async {
    if (!_isAuthPath(options)) {
      final tokens = await _store.read();
      if (tokens != null) {
        options.headers['Authorization'] = 'Bearer ${tokens.accessToken}';
      }
    }
    handler.next(options);
  }

  @override
  Future<void> onError(
    DioException err,
    ErrorInterceptorHandler handler,
  ) async {
    final options = err.requestOptions;
    if (err.response?.statusCode != 401 || _isAuthPath(options)) {
      return handler.next(err);
    }

    final tokens = await _store.read();
    if (tokens == null) {
      _onSessionExpired();
      return handler.next(err);
    }

    var access = tokens.accessToken;
    final sent = options.headers['Authorization'];
    // If another request already refreshed while this one was in flight,
    // just retry with the current token.
    if (sent == 'Bearer $access') {
      try {
        final session = await _refresh(tokens.refreshToken);
        await _store.write(
          StoredTokens(session.accessToken, session.refreshToken),
        );
        access = session.accessToken;
      } on AuthException catch (e) {
        if (e.failure != AuthFailure.network) {
          await _store.clear();
          _onSessionExpired();
        }
        return handler.next(err);
      }
    }

    try {
      options.headers['Authorization'] = 'Bearer $access';
      handler.resolve(await _retryDio.fetch<Object?>(options));
    } on DioException catch (e) {
      handler.next(e);
    }
  }
}
