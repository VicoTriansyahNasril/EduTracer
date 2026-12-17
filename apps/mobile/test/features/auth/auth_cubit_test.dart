import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/auth/data/auth_api.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/data/token_store.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

class _MockApi extends Mock implements AuthApi {}

const _s1 = Membership(
  schoolId: 's1',
  schoolName: 'SMA Satu',
  roles: [SchoolRole.teacher],
);
const _s2 = Membership(
  schoolId: 's2',
  schoolName: 'SMP Dua',
  roles: [SchoolRole.parent],
);

Session _session({
  String access = 'a1',
  String refresh = 'r1',
  String? school = 's1',
  List<Membership> memberships = const [_s1],
}) => Session(
  accessToken: access,
  refreshToken: refresh,
  expiresIn: 900,
  activeSchoolId: school,
  roles: const [SchoolRole.teacher],
  memberships: memberships,
);

Me _me({String? school = 's1', List<Membership> memberships = const [_s1]}) =>
    Me(
      id: 'u1',
      name: 'Rina',
      email: 'rina@example.com',
      phone: null,
      activeSchoolId: school,
      roles: school == null ? const [] : const [SchoolRole.teacher],
      memberships: memberships,
    );

void main() {
  late _MockApi api;
  late MemoryTokenStore store;

  setUp(() {
    api = _MockApi();
    store = MemoryTokenStore();
  });

  AuthCubit build() => AuthCubit(api, store);

  group('restore', () {
    blocTest<AuthCubit, AuthState>(
      'without tokens goes to login',
      build: build,
      act: (c) => c.restore(),
      expect: () => [const Unauthenticated()],
    );

    blocTest<AuthCubit, AuthState>(
      'with valid tokens loads the profile',
      setUp: () async {
        await store.write(const StoredTokens('a1', 'r1'));
        when(() => api.me('a1')).thenAnswer((_) async => _me());
      },
      build: build,
      act: (c) => c.restore(),
      expect: () => [Authenticated(_me())],
    );

    blocTest<AuthCubit, AuthState>(
      'refreshes an expired access token first',
      setUp: () async {
        await store.write(const StoredTokens('a0', 'r0'));
        when(() => api.me('a0'))
            .thenThrow(const AuthException(AuthFailure.sessionInvalid));
        when(() => api.refresh('r0')).thenAnswer((_) async => _session());
        when(() => api.me('a1')).thenAnswer((_) async => _me());
      },
      build: build,
      act: (c) => c.restore(),
      expect: () => [Authenticated(_me())],
      verify: (_) async =>
          expect(await store.read(), const StoredTokens('a1', 'r1')),
    );

    blocTest<AuthCubit, AuthState>(
      'a rejected refresh token clears storage',
      setUp: () async {
        await store.write(const StoredTokens('a0', 'r0'));
        when(() => api.me('a0'))
            .thenThrow(const AuthException(AuthFailure.sessionInvalid));
        when(() => api.refresh('r0'))
            .thenThrow(const AuthException(AuthFailure.sessionInvalid));
      },
      build: build,
      act: (c) => c.restore(),
      expect: () => [const Unauthenticated(sessionExpired: true)],
      verify: (_) async => expect(await store.read(), isNull),
    );
  });

  group('login', () {
    blocTest<AuthCubit, AuthState>(
      'with one school goes straight home',
      setUp: () {
        when(() => api.login('rina@example.com', 'rahasia'))
            .thenAnswer((_) async => _session());
        when(() => api.me('a1')).thenAnswer((_) async => _me());
      },
      build: build,
      act: (c) => c.login(' Rina@Example.com ', 'rahasia'),
      expect: () => [
        const Unauthenticated(submitting: true),
        Authenticated(_me()),
      ],
      verify: (_) async =>
          expect(await store.read(), const StoredTokens('a1', 'r1')),
    );

    blocTest<AuthCubit, AuthState>(
      'with several schools asks which one',
      setUp: () {
        when(() => api.login(any(), any())).thenAnswer(
          (_) async => _session(school: null, memberships: [_s1, _s2]),
        );
        when(
          () => api.me('a1'),
        ).thenAnswer((_) async => _me(school: null, memberships: [_s1, _s2]));
      },
      build: build,
      act: (c) => c.login('rina@example.com', 'rahasia'),
      expect: () => [
        const Unauthenticated(submitting: true),
        const SchoolSelectionRequired([_s1, _s2]),
      ],
    );

    blocTest<AuthCubit, AuthState>(
      'reports failures',
      setUp: () =>
          when(() => api.login(any(), any()))
              .thenThrow(const AuthException(AuthFailure.invalidCredentials)),
      build: build,
      act: (c) => c.login('rina@example.com', 'salah'),
      expect: () => [
        const Unauthenticated(submitting: true),
        const Unauthenticated(failure: AuthFailure.invalidCredentials),
      ],
    );
  });

  blocTest<AuthCubit, AuthState>(
    'selectSchool switches and loads the profile',
    setUp: () async {
      await store.write(const StoredTokens('a1', 'r1'));
      when(() => api.switchSchool('a1', 's2', 'r1'))
          .thenAnswer((_) async => _session(access: 'a2', refresh: 'r2'));
      when(() => api.me('a2'))
          .thenAnswer((_) async => _me(school: 's2', memberships: [_s1, _s2]));
    },
    build: build,
    act: (c) => c.selectSchool('s2'),
    expect: () => [
      Authenticated(_me(school: 's2', memberships: [_s1, _s2])),
    ],
    verify: (_) async =>
        expect(await store.read(), const StoredTokens('a2', 'r2')),
  );

  blocTest<AuthCubit, AuthState>(
    'changeSchool shows the picker for the current memberships',
    build: build,
    seed: () => Authenticated(_me(memberships: [_s1, _s2])),
    act: (c) => c.changeSchool(),
    expect: () => [
      const SchoolSelectionRequired([_s1, _s2]),
    ],
  );

  blocTest<AuthCubit, AuthState>(
    'logout revokes the refresh token and clears storage',
    setUp: () async {
      await store.write(const StoredTokens('a1', 'r1'));
      when(() => api.logout('r1')).thenAnswer((_) async {});
    },
    build: build,
    seed: () => Authenticated(_me()),
    act: (c) => c.logout(),
    expect: () => [const Unauthenticated()],
    verify: (_) async {
      verify(() => api.logout('r1')).called(1);
      expect(await store.read(), isNull);
    },
  );

  blocTest<AuthCubit, AuthState>(
    'logout still signs out when the server is unreachable',
    setUp: () async {
      await store.write(const StoredTokens('a1', 'r1'));
      when(() => api.logout('r1'))
          .thenThrow(const AuthException(AuthFailure.network));
    },
    build: build,
    seed: () => Authenticated(_me()),
    act: (c) => c.logout(),
    expect: () => [const Unauthenticated()],
  );

  blocTest<AuthCubit, AuthState>(
    'sessionExpired returns to login with a notice',
    build: build,
    seed: () => Authenticated(_me()),
    act: (c) => c.sessionExpired(),
    expect: () => [const Unauthenticated(sessionExpired: true)],
  );
}
