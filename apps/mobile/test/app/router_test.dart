import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/app/router.dart';
import 'package:edutracer/features/attendance/data/attendance_api.dart';
import 'package:edutracer/features/attendance/data/attendance_models.dart';
import 'package:edutracer/features/attendance/presentation/session_page.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/notifications/presentation/notifications_cubit.dart';
import 'package:edutracer/features/notifications/presentation/notifications_page.dart';
import 'package:edutracer/features/schedule/data/schedule_api.dart';
import 'package:edutracer/features/schedule/data/schedule_models.dart';
import 'package:edutracer/features/schedule/presentation/schedule_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

class _MockAuth extends MockCubit<AuthState> implements AuthCubit {}

class _MockScheduleApi extends Mock implements ScheduleApi {}

class _MockAttendanceApi extends Mock implements AttendanceApi {}

class _MockNotifications extends MockCubit<NotificationsState>
    implements NotificationsCubit {}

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
    final notifications = _MockNotifications();
    when(() => notifications.state).thenReturn(const NotificationsState());
    final attendance = _MockAttendanceApi();
    when(() => attendance.session('sesi-1')).thenAnswer(
      (_) async => SessionDetail(
        AttendanceSession(
          id: 'sesi-1',
          date: DateTime(2026, 12, 14),
          method: AttendanceMethod.manual,
          isOpen: true,
          className: 'X-1',
          subjectName: 'Matematika',
          canManage: true,
        ),
        const [],
      ),
    );

    await tester.pumpWidget(
      MultiRepositoryProvider(
        providers: [
          RepositoryProvider<ScheduleApi>.value(value: api),
          RepositoryProvider<AttendanceApi>.value(value: attendance),
        ],
        child: MultiBlocProvider(
          providers: [
            BlocProvider<AuthCubit>.value(value: auth),
            BlocProvider<NotificationsCubit>.value(value: notifications),
          ],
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

    router.go(Routes.attendanceSession('sesi-1'));
    await tester.pumpAndSettle();
    expect(find.byType(SessionPage), findsOneWidget);
    expect(find.text('Matematika · X-1'), findsOneWidget);

    router.go(Routes.notifications);
    await tester.pumpAndSettle();
    expect(find.byType(NotificationsPage), findsOneWidget);
  });
}
