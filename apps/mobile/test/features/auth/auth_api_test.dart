import 'package:dio/dio.dart';
import 'package:edutracer/features/auth/data/auth_api.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';

void main() {
  late FakeAdapter adapter;
  late AuthApi api;

  void respond(FakeResponder responder) {
    adapter = FakeAdapter(responder);
    final dio = Dio(BaseOptions(baseUrl: 'http://api.test'))
      ..httpClientAdapter = adapter;
    api = AuthApi(dio);
  }

  Future<AuthFailure> failureOf(Future<Object?> future) async {
    try {
      await future;
    } on AuthException catch (e) {
      return e.failure;
    }
    fail('expected AuthException');
  }

  test('login posts credentials and parses the session', () async {
    respond(
      (_) async => FakeResponse(
        200,
        tokenJson(
          roles: ['teacher', 'parent', 'mystery'],
          memberships: [
            {
              'school_id': 's1',
              'school_name': 'SMA Satu',
              'roles': ['teacher', 'parent'],
            },
          ],
        ),
      ),
    );

    final session = await api.login('rina@example.com', 'rahasia');

    expect(adapter.seen.single.path, '/v1/auth/login');
    expect(adapter.seen.single.body, {
      'email': 'rina@example.com',
      'password': 'rahasia',
    });
    expect(session.accessToken, 'access-1');
    expect(session.refreshToken, 'refresh-1');
    expect(session.activeSchoolId, 's1');
    expect(session.roles, [SchoolRole.teacher, SchoolRole.parent]);
    expect(session.memberships.single.schoolName, 'SMA Satu');
    expect(session.memberships.single.roles, [
      SchoolRole.teacher,
      SchoolRole.parent,
    ]);
  });

  test('switchSchool sends the bearer token and the refresh token', () async {
    respond((_) async => FakeResponse(200, tokenJson(activeSchoolId: 's2')));

    final session = await api.switchSchool('access-1', 's2', 'refresh-1');

    final req = adapter.seen.single;
    expect(req.path, '/v1/auth/switch-school');
    expect(req.headers['Authorization'], 'Bearer access-1');
    expect(req.body, {'school_id': 's2', 'refresh_token': 'refresh-1'});
    expect(session.activeSchoolId, 's2');
  });

  test('me parses the profile', () async {
    respond((_) async => FakeResponse(200, meJson()));

    final me = await api.me('access-1');

    expect(adapter.seen.single.headers['Authorization'], 'Bearer access-1');
    expect(me.name, 'Rina');
    expect(me.activeSchoolId, 's1');
    expect(me.roles, [SchoolRole.teacher]);
  });

  test('logout posts the refresh token', () async {
    respond((_) async => const FakeResponse(204));

    await api.logout('refresh-1');

    expect(adapter.seen.single.path, '/v1/auth/logout');
    expect(adapter.seen.single.body, {'refresh_token': 'refresh-1'});
  });

  final cases = {
    ('invalid-credentials', 401): AuthFailure.invalidCredentials,
    ('account-disabled', 403): AuthFailure.accountDisabled,
    ('no-active-membership', 403): AuthFailure.noActiveMembership,
    ('too-many-requests', 429): AuthFailure.tooManyAttempts,
    ('invalid-refresh-token', 401): AuthFailure.sessionInvalid,
    ('something-else', 400): AuthFailure.unknown,
  };
  for (final MapEntry(key: (slug, status), value: expected) in cases.entries) {
    test('maps $slug to $expected', () async {
      respond((_) async => FakeResponse(status, problem(slug, status)));
      expect(await failureOf(api.login('a@b.c', 'x')), expected);
    });
  }

  test('maps connection errors to network', () async {
    respond(
      (options) async => throw DioException.connectionError(
        requestOptions: options,
        reason: 'offline',
      ),
    );
    expect(await failureOf(api.login('a@b.c', 'x')), AuthFailure.network);
  });
}
