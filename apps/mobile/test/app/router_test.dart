import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/app/router.dart';
import 'package:edutracer/features/assignments/data/assignment_models.dart';
import 'package:edutracer/features/assignments/data/assignments_api.dart';
import 'package:edutracer/features/assignments/presentation/assignment_detail_page.dart';
import 'package:edutracer/features/assignments/presentation/assignments_page.dart';
import 'package:edutracer/features/assignments/presentation/submissions_page.dart';
import 'package:edutracer/features/attendance/data/attendance_api.dart';
import 'package:edutracer/features/attendance/data/attendance_models.dart';
import 'package:edutracer/features/attendance/presentation/session_page.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/grades/data/grade_models.dart';
import 'package:edutracer/features/grades/data/grades_api.dart';
import 'package:edutracer/features/grades/presentation/grade_entry_page.dart';
import 'package:edutracer/features/grades/presentation/grade_item_form_page.dart';
import 'package:edutracer/features/grades/presentation/gradebook_page.dart';
import 'package:edutracer/features/grades/presentation/my_grades_page.dart';
import 'package:edutracer/features/grades/presentation/report_cards_page.dart';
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

class _MockAssignmentsApi extends Mock implements AssignmentsApi {}

class _MockGradesApi extends Mock implements GradesApi {}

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

    final assignments = _MockAssignmentsApi();
    when(() => assignments.list())
        .thenAnswer((_) async => const AssignmentPage([], null));
    when(() => assignments.detail('t1'))
        .thenThrow(const AssignmentException(AssignmentFailure.notFound));
    when(() => assignments.submissions('t1')).thenAnswer((_) async => []);

    final grades = _MockGradesApi();
    when(() => grades.myClassSubjects()).thenAnswer((_) async => []);
    when(() => grades.activeTerms()).thenAnswer((_) async => []);
    when(() => grades.assignmentOptions('cs1')).thenAnswer((_) async => []);
    when(() => grades.detail('g1'))
        .thenThrow(const GradeException(GradeFailure.notFound));
    when(() => grades.myGrades()).thenAnswer(
      (_) async => const MyGrades(
        terms: [],
        term: null,
        className: null,
        subjects: [],
        average: null,
      ),
    );
    when(() => grades.reportCards()).thenAnswer((_) async => []);
    when(() => grades.reportCard('r1'))
        .thenThrow(const GradeException(GradeFailure.notFound));

    await tester.pumpWidget(
      MultiRepositoryProvider(
        providers: [
          RepositoryProvider<ScheduleApi>.value(value: api),
          RepositoryProvider<AttendanceApi>.value(value: attendance),
          RepositoryProvider<AssignmentsApi>.value(value: assignments),
          RepositoryProvider<GradesApi>.value(value: grades),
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

    router.go(Routes.assignments(SchoolRole.teacher));
    await tester.pumpAndSettle();
    expect(find.byType(AssignmentsPage), findsOneWidget);
    expect(Routes.assignments(SchoolRole.student), '/tugas/peran/student');

    router.go(Routes.assignment('t1'));
    await tester.pumpAndSettle();
    expect(find.byType(AssignmentDetailPage), findsOneWidget);

    router.go(Routes.assignmentSubmissions('t1'));
    await tester.pumpAndSettle();
    expect(find.byType(SubmissionsPage), findsOneWidget);

    router.go('/tugas/peran/parent');
    await tester.pumpAndSettle();
    expect(find.byType(AssignmentsPage), findsNothing);

    router.go(Routes.gradebook);
    await tester.pumpAndSettle();
    expect(find.byType(GradebookPage), findsOneWidget);

    router.go(Routes.gradeItemNew(classSubjectId: 'cs1', termId: 'tm1'));
    await tester.pumpAndSettle();
    expect(find.byType(GradeItemFormPage), findsOneWidget);

    router.go(Routes.gradeItemNewPath);
    await tester.pumpAndSettle();
    expect(find.byType(GradebookPage), findsOneWidget, reason: 'no target');

    router.go(Routes.gradeItem('g1'));
    await tester.pumpAndSettle();
    expect(find.byType(GradeEntryPage), findsOneWidget);

    router.go(Routes.myGrades);
    await tester.pumpAndSettle();
    expect(find.byType(MyGradesPage), findsOneWidget);

    router.go(Routes.reportCards);
    await tester.pumpAndSettle();
    expect(find.byType(ReportCardsPage), findsOneWidget);

    router.go(Routes.reportCard('r1'));
    await tester.pumpAndSettle();
    expect(find.byType(ReportCardPage), findsOneWidget);
  });
}
