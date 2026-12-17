import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/guardians/data/guardian_models.dart';
import 'package:edutracer/features/guardians/data/guardians_api.dart';
import 'package:edutracer/features/home/presentation/home_page.dart';
import 'package:edutracer/features/notifications/presentation/notifications_cubit.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:mocktail/mocktail.dart';

class _MockAuth extends MockCubit<AuthState> implements AuthCubit {}

class _MockNotifications extends MockCubit<NotificationsState>
    implements NotificationsCubit {}

class _MockGuardians extends Mock implements GuardiansApi {}

Me _me(List<SchoolRole> roles, {bool twoSchools = false}) => Me(
  id: 'u1',
  name: 'Rina',
  email: 'rina@example.com',
  phone: null,
  activeSchoolId: 's1',
  roles: roles,
  memberships: [
    Membership(schoolId: 's1', schoolName: 'SMA Satu', roles: roles),
    if (twoSchools)
      const Membership(
        schoolId: 's2',
        schoolName: 'SMP Dua',
        roles: [SchoolRole.student],
      ),
  ],
);

var children = <Child>[];

void main() {
  late _MockAuth auth;
  late _MockNotifications notifications;
  late _MockGuardians guardians;

  setUp(() {
    auth = _MockAuth();
    notifications = _MockNotifications();
    guardians = _MockGuardians();
    when(() => guardians.children()).thenAnswer((_) async => children);
    when(() => notifications.state)
        .thenReturn(const NotificationsState(unreadCount: 3));
    when(() => auth.logout()).thenAnswer((_) async {});
  });

  Future<void> pump(WidgetTester tester, Me me) async {
    when(() => auth.state).thenReturn(Authenticated(me));
    await tester.pumpWidget(
      RepositoryProvider<GuardiansApi>.value(
        value: guardians,
        child: MultiBlocProvider(
          providers: [
            BlocProvider<AuthCubit>.value(value: auth),
            BlocProvider<NotificationsCubit>.value(value: notifications),
          ],
          child: const MaterialApp(home: HomePage()),
        ),
      ),
    );
  }

  final homes = {
    SchoolRole.teacher: 'Beranda Guru',
    SchoolRole.parent: 'Beranda Orang Tua',
    SchoolRole.student: 'Beranda Siswa',
    SchoolRole.schoolAdmin: 'Beranda Admin Sekolah',
  };
  homes.forEach((role, title) {
    testWidgets('shows "$title" for $role', (tester) async {
      await pump(tester, _me([role]));
      expect(find.text(title), findsOneWidget);
      expect(find.text('SMA Satu'), findsOneWidget);
      expect(find.byType(SegmentedButton<SchoolRole>), findsNothing);
    });
  });

  testWidgets('teacher home links to the teaching schedule', (tester) async {
    await pump(tester, _me([SchoolRole.teacher]));
    expect(find.text('Jadwal mengajar'), findsOneWidget);
    expect(find.text('Jadwal pelajaran'), findsNothing);
  });

  testWidgets('student home links to the class schedule', (tester) async {
    await pump(tester, _me([SchoolRole.student]));
    expect(find.text('Jadwal pelajaran'), findsOneWidget);
    expect(find.text('Jadwal mengajar'), findsNothing);
  });

  testWidgets('parent home explains the missing child link', (tester) async {
    children = [];
    await pump(tester, _me([SchoolRole.parent]));
    await tester.pumpAndSettle();
    expect(find.textContaining('Belum ada anak yang tertaut'), findsOneWidget);
    expect(find.text('Tautkan anak'), findsOneWidget);
    expect(find.text('Jadwal mengajar'), findsNothing);
    expect(find.text('Jadwal pelajaran'), findsNothing);
  });

  testWidgets('schedule button opens the role schedule route', (tester) async {
    when(() => auth.state).thenReturn(Authenticated(_me([SchoolRole.student])));
    final router = GoRouter(
      routes: [
        GoRoute(path: '/', builder: (_, _) => const HomePage()),
        GoRoute(
          path: '/jadwal/:role',
          builder: (_, state) => Text('jadwal ${state.pathParameters['role']}'),
        ),
      ],
    );
    await tester.pumpWidget(
      RepositoryProvider<GuardiansApi>.value(
        value: guardians,
        child: MultiBlocProvider(
          providers: [
            BlocProvider<AuthCubit>.value(value: auth),
            BlocProvider<NotificationsCubit>.value(value: notifications),
          ],
          child: MaterialApp.router(routerConfig: router),
        ),
      ),
    );

    await tester.tap(find.text('Jadwal pelajaran'));
    await tester.pumpAndSettle();

    expect(find.text('jadwal student'), findsOneWidget);
  });

  testWidgets('teacher wins over parent and roles can be switched', (
    tester,
  ) async {
    await pump(tester, _me([SchoolRole.parent, SchoolRole.teacher]));
    expect(find.text('Beranda Guru'), findsOneWidget);

    await tester.tap(find.text('Orang Tua'));
    await tester.pump();
    expect(find.text('Beranda Orang Tua'), findsOneWidget);
  });

  testWidgets('menu offers logout and hides school switch for one school', (
    tester,
  ) async {
    await pump(tester, _me([SchoolRole.teacher]));
    await tester.tap(find.byTooltip('Menu'));
    await tester.pumpAndSettle();

    expect(find.text('Ganti sekolah'), findsNothing);
    await tester.tap(find.text('Keluar'));
    await tester.pumpAndSettle();
    verify(() => auth.logout()).called(1);
  });

  testWidgets('menu offers school switch with several schools', (tester) async {
    await pump(tester, _me([SchoolRole.teacher], twoSchools: true));
    await tester.tap(find.byTooltip('Menu'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Ganti sekolah'));
    await tester.pumpAndSettle();
    verify(() => auth.changeSchool()).called(1);
  });

  testWidgets('student home offers QR scanning and own attendance', (
    tester,
  ) async {
    await pump(tester, _me([SchoolRole.student]));
    expect(find.text('Pindai QR presensi'), findsOneWidget);
    expect(find.text('Kehadiran saya'), findsOneWidget);
  });

  for (final (role, label) in [
    (SchoolRole.teacher, 'Tugas'),
    (SchoolRole.student, 'Tugas saya'),
  ]) {
    testWidgets('$role home links to assignments', (tester) async {
      await pump(tester, _me([role]));
      expect(find.text(label), findsOneWidget);
    });
  }

  testWidgets('parent home has no assignment entry yet', (tester) async {
    await pump(tester, _me([SchoolRole.parent]));
    expect(find.text('Tugas'), findsNothing);
    expect(find.text('Tugas saya'), findsNothing);
    expect(find.text('Nilai saya'), findsNothing);
  });

  testWidgets('teacher home links to the gradebook', (tester) async {
    await pump(tester, _me([SchoolRole.teacher]));
    expect(find.text('Nilai'), findsOneWidget);
    expect(find.text('Rapot'), findsNothing);
  });

  testWidgets('student home links to own grades and report cards', (
    tester,
  ) async {
    await pump(tester, _me([SchoolRole.student]));
    expect(find.text('Nilai saya'), findsOneWidget);
    expect(find.text('Rapot'), findsOneWidget);
  });

  testWidgets('teacher home has no scan button', (tester) async {
    await pump(tester, _me([SchoolRole.teacher]));
    expect(find.text('Pindai QR presensi'), findsNothing);
  });

  testWidgets('the bell shows the unread count', (tester) async {
    await pump(tester, _me([SchoolRole.parent]));
    expect(find.byTooltip('Notifikasi'), findsOneWidget);
    expect(find.text('3'), findsOneWidget);
  });
}
