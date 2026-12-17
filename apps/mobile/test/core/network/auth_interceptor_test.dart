import 'package:dio/dio.dart';
import 'package:edutracer/core/network/auth_interceptor.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/data/token_store.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';

Session session(String access, String refresh) => Session(
  accessToken: access,
  refreshToken: refresh,
  expiresIn: 900,
  activeSchoolId: 's1',
  roles: const [SchoolRole.teacher],
  memberships: const [],
);

void main() {
  late MemoryTokenStore store;
  late FakeAdapter adapter;
  late Dio dio;
  late int refreshCalls;
  late int expiredCalls;
  late Future<Session> Function(String) refresh;

  /// The server accepts only [validToken]; everything else is a 401.
  var validToken = 'access-1';

  setUp(() async {
    store = MemoryTokenStore();
    await store.write(const StoredTokens('access-1', 'refresh-1'));
    refreshCalls = 0;
    expiredCalls = 0;
    validToken = 'access-1';
    refresh = (token) async {
      refreshCalls++;
      await Future<void>.delayed(const Duration(milliseconds: 10));
      validToken = 'access-2';
      return session('access-2', 'refresh-2');
    };
    adapter = FakeAdapter((options) async {
      if (options.headers['Authorization'] == 'Bearer $validToken') {
        return const FakeResponse(200, {'ok': true});
      }
      return FakeResponse(401, problem('invalid-token', 401));
    });
    final options = BaseOptions(baseUrl: 'http://api.test');
    final retryDio = Dio(options)..httpClientAdapter = adapter;
    dio = Dio(options)
      ..httpClientAdapter = adapter
      ..interceptors.add(
        AuthInterceptor(
          store: store,
          refresh: (t) => refresh(t),
          onSessionExpired: () => expiredCalls++,
          retryDio: retryDio,
        ),
      );
  });

  test('adds bearer token', () async {
    await dio.get<Object?>('/v1/me');
    expect(adapter.seen.single.headers['Authorization'], 'Bearer access-1');
    expect(refreshCalls, 0);
  });

  test('refreshes and retries on 401', () async {
    validToken = 'access-0'; // stored access token has expired

    final res = await dio.get<Object?>('/v1/me');

    expect(res.statusCode, 200);
    expect(refreshCalls, 1);
    expect(await store.read(), const StoredTokens('access-2', 'refresh-2'));
    expect(adapter.seen.last.headers['Authorization'], 'Bearer access-2');
  });

  test('concurrent 401s trigger a single refresh', () async {
    validToken = 'access-0';

    final results = await Future.wait([
      dio.get<Object?>('/v1/me'),
      dio.get<Object?>('/v1/school/members'),
      dio.get<Object?>('/v1/schools/s1'),
    ]);

    expect(results.map((r) => r.statusCode), [200, 200, 200]);
    expect(refreshCalls, 1);
  });

  test('refresh failure clears tokens and reports session expired', () async {
    validToken = 'access-0';
    refresh = (_) async {
      refreshCalls++;
      throw const AuthException(AuthFailure.sessionInvalid);
    };

    await expectLater(
      dio.get<Object?>('/v1/me'),
      throwsA(
        isA<DioException>().having(
          (e) => e.response?.statusCode,
          'status',
          401,
        ),
      ),
    );
    expect(await store.read(), isNull);
    expect(expiredCalls, 1);
  });

  test('network failure during refresh keeps the tokens', () async {
    validToken = 'access-0';
    refresh = (_) async => throw const AuthException(AuthFailure.network);

    await expectLater(dio.get<Object?>('/v1/me'), throwsA(isA<DioException>()));
    expect(await store.read(), isNotNull);
    expect(expiredCalls, 0);
  });

  test('does not refresh for auth endpoints', () async {
    validToken = 'access-0';

    await expectLater(
      dio.post<Object?>('/v1/auth/switch-school'),
      throwsA(isA<DioException>()),
    );
    expect(refreshCalls, 0);
    expect(adapter.seen.single.headers.containsKey('Authorization'), isFalse);
  });

  test('without stored tokens a 401 reports session expired', () async {
    await store.clear();

    await expectLater(dio.get<Object?>('/v1/me'), throwsA(isA<DioException>()));
    expect(refreshCalls, 0);
    expect(expiredCalls, 1);
  });
}
