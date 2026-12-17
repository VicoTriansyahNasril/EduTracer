import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/app/router.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/schedule/data/schedule_api.dart';
import 'package:edutracer/features/schedule/data/schedule_models.dart';
import 'package:edutracer/features/schedule/presentation/schedule_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

class _MockAuth extends MockCubit<AuthState> implements AuthCubit {}

class _MockScheduleApi extends Mock implements ScheduleApi {}

void main() {
  const me = Me(
    id: 'u1',
    name: 'Rina',
    email: 'rina@example.com',
    phone: null,
    activeSchoolId: 's1',
    roles: [SchoolRole.teacher],
    memberships: [],
  );

  test('unknown state waits on the splash screen', () {
    expect(redirectFor(const AuthUnknown(), '/'), '/splash');
    expect(redirectFor(const AuthUnknown(), '/splash'), isNull);
  });

  test('signed-out users always land on login', () {
    expect(redirectFor(const Unauthenticated(), '/'), '/login');
    expect(redirectFor(const Unauthenticated(), '/pilih-sekolah'), '/login');
    expect(redirectFor(const Unauthenticated(), '/login'), isNull);
  });

  test('school selection forces the picker', () {
    expect(
      redirectFor(const SchoolSelectionRequired([]), '/'),
      '/pilih-sekolah',
    );
    expect(
      redirectFor(const SchoolSelectionRequired([]), '/pilih-sekolah'),
      isNull,
    );
  });

  test('signed-in users leave the auth screens', () {
    expect(redirectFor(const Authenticated(me), '/login'), '/');
    expect(redirectFor(const Authenticated(me), '/splash'), '/');
    expect(redirectFor(const Authenticated(me), '/pilih-sekolah'), '/');
    expect(redirectFor(const Authenticated(me), '/'), isNull);
    expect(redirectFor(const Authenticated(me), '/jadwal/teacher'), isNull);
  });

  test('schedule routes exist only for teacher and student', () {
    expect(Routes.schedule(SchoolRole.teacher), '/jadwal/teacher');
    expect(Routes.schedule(SchoolRole.student), '/jadwal/student');
    expect(scheduleRoleFrom('teacher'), SchoolRole.teacher);
    expect(scheduleRoleFrom('student'), SchoolRole.student);
    expect(scheduleRoleFrom('parent'), isNull);
    expect(scheduleRoleFrom(null), isNull);
  });

  testWidgets('router builds /jadwal/teacher', (tester) async {
    final auth = _MockAuth();
    when(() => auth.state).thenReturn(const Authenticated(me));
    final api = _MockScheduleApi();
    when(() => api.weekly(SchoolRole.teacher)).thenAnswer(
      (_) async => const WeeklySchedule(
        role: SchoolRole.teacher,
        academicYearId: null,
        slots: [],
      ),
    );
    final router = buildRouter(auth);
    addTearDown(router.dispose);

    await tester.pumpWidget(
      RepositoryProvider<ScheduleApi>.value(
        value: api,
        child: BlocProvider<AuthCubit>.value(
          value: auth,
          child: MaterialApp.router(routerConfig: router),
        ),
      ),
    );
    router.go('/jadwal/teacher');
    await tester.pumpAndSettle();

    expect(find.byType(SchedulePage), findsOneWidget);
    expect(find.text('Jadwal Mengajar'), findsOneWidget);

    router.go('/jadwal/parent');
    await tester.pumpAndSettle();
    expect(find.byType(SchedulePage), findsNothing);
  });
}
