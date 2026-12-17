import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/home/presentation/home_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:mocktail/mocktail.dart';

class _MockAuth extends MockCubit<AuthState> implements AuthCubit {}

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

void main() {
  late _MockAuth auth;

  setUp(() {
    auth = _MockAuth();
    when(() => auth.logout()).thenAnswer((_) async {});
  });

  Future<void> pump(WidgetTester tester, Me me) async {
    when(() => auth.state).thenReturn(Authenticated(me));
    await tester.pumpWidget(
      BlocProvider<AuthCubit>.value(
        value: auth,
        child: const MaterialApp(home: HomePage()),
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
    await pump(tester, _me([SchoolRole.parent]));
    expect(find.textContaining('menautkan akun Anda'), findsOneWidget);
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
      BlocProvider<AuthCubit>.value(
        value: auth,
        child: MaterialApp.router(routerConfig: router),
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
}
