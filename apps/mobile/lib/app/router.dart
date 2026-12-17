import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:go_router/go_router.dart';

import '../features/assignments/presentation/assignment_detail_page.dart';
import '../features/assignments/presentation/assignment_form_page.dart';
import '../features/assignments/presentation/assignments_page.dart';
import '../features/assignments/presentation/submission_form_page.dart';
import '../features/assignments/presentation/submissions_page.dart';
import '../features/attendance/presentation/my_attendance_page.dart';
import '../features/attendance/presentation/scan_page.dart';
import '../features/attendance/presentation/session_page.dart';
import '../features/auth/data/auth_models.dart';
import '../features/auth/presentation/auth_cubit.dart';
import '../features/auth/presentation/login_page.dart';
import '../features/auth/presentation/school_picker_page.dart';
import '../features/auth/presentation/splash_page.dart';
import '../features/grades/presentation/grade_entry_page.dart';
import '../features/grades/presentation/grade_item_form_page.dart';
import '../features/grades/presentation/gradebook_page.dart';
import '../features/grades/presentation/my_grades_page.dart';
import '../features/grades/presentation/report_cards_page.dart';
import '../features/guardians/presentation/link_child_page.dart';
import '../features/leave/presentation/leave_detail_page.dart';
import '../features/leave/presentation/leave_form_page.dart';
import '../features/leave/presentation/leave_requests_page.dart';
import '../features/announcements/presentation/announcements_page.dart';
import '../features/home/presentation/home_page.dart';
import '../features/notifications/presentation/notifications_page.dart';
import '../features/schedule/presentation/schedule_page.dart';

abstract final class Routes {
  static const splash = '/splash';
  static const login = '/login';
  static const pickSchool = '/pilih-sekolah';
  static const home = '/';
  static const schedulePattern = '/jadwal/:role';
  static const attendanceScan = '/presensi/pindai';
  static const attendanceSessionPattern = '/presensi/sesi/:id';
  static const myAttendance = '/kehadiran';
  static const notifications = '/notifikasi';
  static const assignmentsPattern = '/tugas/peran/:role';
  static const assignmentNew = '/tugas/baru';
  static const assignmentPattern = '/tugas/:id';

  static const gradebook = '/nilai/guru';
  static const gradeItemNewPath = '/nilai/item/baru';
  static const gradeItemPattern = '/nilai/item/:id';
  static const myGrades = '/nilai/saya';
  static const reportCards = '/rapot';
  static const reportCardPattern = '/rapot/:id';
  static const linkChild = '/anak/tautkan';
  static const leaveRequests = '/izin';
  static const leaveNew = '/izin/baru';
  static const leavePattern = '/izin/:id';
  static const announcements = '/pengumuman';
  static const announcementPattern = '/pengumuman/:id';

  static String leave(String id) => '/izin/$id';
  static String announcement(String id) => '/pengumuman/$id';

  /// Query parameter selecting a linked child on student pages (parents).
  static const childParam = 'anak';

  /// [path] showing the linked child [studentId] (parents); unchanged when
  /// [studentId] is null.
  static String forChild(String path, String? studentId) {
    if (studentId == null) return path;
    final uri = Uri.parse(path);
    return uri
        .replace(
          queryParameters: {...uri.queryParameters, childParam: studentId},
        )
        .toString();
  }

  static String reportCardsOf({String? studentId}) =>
      forChild(reportCards, studentId);

  /// New grade item of a class subject in a term.
  static String gradeItemNew({
    required String classSubjectId,
    required String termId,
  }) => Uri(
    path: gradeItemNewPath,
    queryParameters: {'class_subject_id': classSubjectId, 'term_id': termId},
  ).toString();
  static String gradeItem(String id) => '/nilai/item/$id';
  static String gradeItemEdit(String id) => '/nilai/item/$id/ubah';
  static String reportCard(String id) => '/rapot/$id';

  /// Assignment list as [role] (teacher or student).
  static String assignments(SchoolRole role) => '/tugas/peran/${role.wire}';
  static String assignment(String id, {String? studentId}) =>
      forChild('/tugas/$id', studentId);
  static String assignmentEdit(String id) => '/tugas/$id/ubah';
  static String assignmentSubmit(String id) => '/tugas/$id/kumpul';
  static String assignmentSubmissions(String id) => '/tugas/$id/pengumpulan';

  /// Roster of one attendance session.
  static String attendanceSession(String id) => '/presensi/sesi/$id';

  /// Weekly schedule as [role] (teacher or student).
  static String schedule(SchoolRole role) => '/jadwal/${role.wire}';
}

/// Roles that have a weekly schedule page; anything else is not a valid
/// `/jadwal/:role` path.
SchoolRole? scheduleRoleFrom(String? wire) => switch (wire) {
  'teacher' => SchoolRole.teacher,
  'student' => SchoolRole.student,
  _ => null,
};

/// Where the app must be for [state]; null means [location] is fine.
String? redirectFor(AuthState state, String location) {
  final target = switch (state) {
    AuthUnknown() => Routes.splash,
    Unauthenticated() => Routes.login,
    SchoolSelectionRequired() => Routes.pickSchool,
    Authenticated() =>
      const {Routes.splash, Routes.login, Routes.pickSchool}.contains(location)
          ? Routes.home
          : null,
  };
  return target == location ? null : target;
}

GoRouter buildRouter(AuthCubit auth) => GoRouter(
  initialLocation: Routes.splash,
  refreshListenable: _StreamListenable(auth.stream),
  redirect: (context, state) => redirectFor(auth.state, state.matchedLocation),
  routes: [
    GoRoute(path: Routes.splash, builder: (_, _) => const SplashPage()),
    GoRoute(path: Routes.login, builder: (_, _) => const LoginPage()),
    GoRoute(
      path: Routes.pickSchool,
      builder: (_, _) => const SchoolPickerPage(),
    ),
    GoRoute(path: Routes.home, builder: (_, _) => const HomePage()),
    GoRoute(
      path: Routes.schedulePattern,
      redirect: (_, state) =>
          scheduleRoleFrom(state.pathParameters['role']) == null
          ? Routes.home
          : null,
      builder: (_, state) => SchedulePage(
        role: scheduleRoleFrom(state.pathParameters['role'])!,
        studentId: _child(state),
      ),
    ),
    GoRoute(path: Routes.attendanceScan, builder: (_, _) => const ScanPage()),
    GoRoute(
      path: Routes.attendanceSessionPattern,
      builder: (_, state) =>
          SessionPage(sessionId: state.pathParameters['id']!),
    ),
    GoRoute(
      path: Routes.myAttendance,
      builder: (_, state) => MyAttendancePage(studentId: _child(state)),
    ),
    GoRoute(
      path: Routes.notifications,
      builder: (_, _) => const NotificationsPage(),
    ),
    GoRoute(
      path: Routes.assignmentsPattern,
      redirect: (_, state) =>
          scheduleRoleFrom(state.pathParameters['role']) == null
          ? Routes.home
          : null,
      builder: (_, state) => AssignmentsPage(
        role: scheduleRoleFrom(state.pathParameters['role'])!,
        studentId: _child(state),
      ),
    ),
    GoRoute(
      path: Routes.assignmentNew,
      builder: (_, _) => const AssignmentFormPage(),
    ),
    GoRoute(
      path: Routes.assignmentPattern,
      builder: (_, state) => AssignmentDetailPage(
        id: state.pathParameters['id']!,
        studentId: _child(state),
      ),
      routes: [
        GoRoute(
          path: 'ubah',
          builder: (_, state) =>
              AssignmentFormPage(id: state.pathParameters['id']!),
        ),
        GoRoute(
          path: 'kumpul',
          builder: (_, state) =>
              SubmissionFormPage(id: state.pathParameters['id']!),
        ),
        GoRoute(
          path: 'pengumpulan',
          builder: (_, state) =>
              SubmissionsPage(id: state.pathParameters['id']!),
        ),
      ],
    ),
    GoRoute(path: Routes.gradebook, builder: (_, _) => const GradebookPage()),
    GoRoute(
      path: Routes.gradeItemNewPath,
      redirect: (_, state) {
        final q = state.uri.queryParameters;
        return q['class_subject_id'] == null || q['term_id'] == null
            ? Routes.gradebook
            : null;
      },
      builder: (_, state) => GradeItemFormPage(
        classSubjectId: state.uri.queryParameters['class_subject_id'],
        termId: state.uri.queryParameters['term_id'],
      ),
    ),
    GoRoute(
      path: Routes.gradeItemPattern,
      builder: (_, state) => GradeEntryPage(id: state.pathParameters['id']!),
      routes: [
        GoRoute(
          path: 'ubah',
          builder: (_, state) =>
              GradeItemFormPage(id: state.pathParameters['id']!),
        ),
      ],
    ),
    GoRoute(
      path: Routes.myGrades,
      builder: (_, state) => MyGradesPage(studentId: _child(state)),
    ),
    GoRoute(
      path: Routes.reportCards,
      builder: (_, state) => ReportCardsPage(studentId: _child(state)),
    ),
    GoRoute(path: Routes.linkChild, builder: (_, _) => const LinkChildPage()),
    GoRoute(
      path: Routes.leaveRequests,
      builder: (_, state) => LeaveRequestsPage(
        studentId: _child(state),
        canSubmit: canSubmitLeave(auth.state, _child(state)),
      ),
    ),
    GoRoute(
      path: Routes.leaveNew,
      builder: (_, state) => LeaveFormPage(studentId: _child(state)),
    ),
    GoRoute(
      path: Routes.leavePattern,
      builder: (_, state) => LeaveDetailPage(id: state.pathParameters['id']!),
    ),
    GoRoute(
      path: Routes.announcements,
      builder: (_, _) => const AnnouncementsPage(),
    ),
    GoRoute(
      path: Routes.announcementPattern,
      builder: (_, state) =>
          AnnouncementDetailPage(id: state.pathParameters['id']!),
    ),
    GoRoute(
      path: Routes.reportCardPattern,
      builder: (_, state) => ReportCardPage(id: state.pathParameters['id']!),
    ),
  ],
);

/// Students submit for themselves, parents for a selected child.
bool canSubmitLeave(AuthState state, String? studentId) => switch (state) {
  Authenticated(:final me) =>
    studentId != null
        ? me.roles.contains(SchoolRole.parent)
        : me.roles.contains(SchoolRole.student),
  _ => false,
};

/// The linked child selected by `?anak=` (parents).
String? _child(GoRouterState state) =>
    state.uri.queryParameters[Routes.childParam];

class _StreamListenable extends ChangeNotifier {
  _StreamListenable(Stream<Object?> stream) {
    _sub = stream.listen((_) => notifyListeners());
  }

  late final StreamSubscription<Object?> _sub;

  @override
  void dispose() {
    _sub.cancel();
    super.dispose();
  }
}
