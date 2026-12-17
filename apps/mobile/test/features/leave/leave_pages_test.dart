import 'package:edutracer/app/router.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/leave/data/leave_api.dart';
import 'package:edutracer/features/leave/data/leave_models.dart';
import 'package:edutracer/features/leave/presentation/leave_detail_page.dart';
import 'package:edutracer/features/leave/presentation/leave_form_page.dart';
import 'package:edutracer/features/leave/presentation/leave_requests_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import 'leave_fixtures.dart';

class _MockApi extends Mock implements LeaveApi {}

class _FakeDraft extends Fake implements LeaveDraft {}

Me _me(List<SchoolRole> roles) => Me(
  id: 'u1',
  name: 'Rina',
  email: 'r@example.com',
  phone: null,
  activeSchoolId: 's1',
  roles: roles,
  memberships: const [],
);

void main() {
  late _MockApi api;

  setUpAll(() => registerFallbackValue(_FakeDraft()));
  setUp(() => api = _MockApi());

  Widget app(Widget page) => RepositoryProvider<LeaveApi>.value(
    value: api,
    child: MaterialApp(home: page),
  );

  LeaveRequestDetail detail(Map<String, Object?> request) =>
      LeaveRequestDetail.fromJson(leaveDetailJson(request: request));

  test('students submit for themselves, parents for a child', () {
    final student = Authenticated(_me([SchoolRole.student]));
    final parent = Authenticated(_me([SchoolRole.parent]));
    final teacher = Authenticated(_me([SchoolRole.teacher]));
    expect(canSubmitLeave(student, null), isTrue);
    expect(canSubmitLeave(parent, null), isFalse);
    expect(canSubmitLeave(parent, 'c1'), isTrue);
    expect(canSubmitLeave(teacher, null), isFalse);
  });

  testWidgets('list filters by status', (tester) async {
    when(
      () => api.list(
        status: any(named: 'status'),
        studentId: 'c1',
      ),
    ).thenAnswer(
      (_) async => LeaveRequestPage([LeaveRequest.fromJson(leaveJson())], null),
    );
    await tester.pumpWidget(
      app(const LeaveRequestsPage(studentId: 'c1', canSubmit: true)),
    );
    await tester.pumpAndSettle();
    expect(find.text('Sari · X-1'), findsOneWidget);
    expect(find.byKey(const Key('new-leave')), findsOneWidget);

    await tester.tap(find.text('Disetujui'));
    await tester.pumpAndSettle();
    verify(() => api.list(status: LeaveStatus.approved, studentId: 'c1'))
        .called(1);
  });

  testWidgets('teachers see no submit button', (tester) async {
    when(() => api.list(status: any(named: 'status')))
        .thenAnswer((_) async => const LeaveRequestPage([], null));
    await tester.pumpWidget(app(const LeaveRequestsPage()));
    await tester.pumpAndSettle();
    expect(find.text('Belum ada surat izin.'), findsOneWidget);
    expect(find.byKey(const Key('new-leave')), findsNothing);
  });

  testWidgets('form sends the draft for the child', (tester) async {
    when(() => api.create(any())).thenAnswer((_) async => detail(leaveJson()));
    await tester.pumpWidget(
      app(LeaveFormPage(studentId: 'c1', today: DateTime(2026, 12, 17))),
    );
    await tester.tap(find.byKey(const Key('submit-leave')));
    await tester.pump();
    expect(find.text('Isi alasan izin.'), findsOneWidget);
    verifyNever(() => api.create(any()));

    await tester.tap(find.byKey(const Key('kind-excused')));
    await tester.enterText(find.byKey(const Key('leave-reason')), 'Acara');
    await tester.tap(find.byKey(const Key('submit-leave')));
    await tester.pumpAndSettle();
    final draft =
        verify(() => api.create(captureAny())).captured.single as LeaveDraft;
    expect(draft.toJson(), {
      'student_id': 'c1',
      'kind': 'excused',
      'starts_on': '2026-12-17',
      'ends_on': '2026-12-17',
      'reason': 'Acara',
      'attachment_ids': <String>[],
    });
  });

  testWidgets('reviewer approves with a note', (tester) async {
    when(() => api.detail('l1'))
        .thenAnswer((_) async => detail(leaveJson(canReview: true)));
    when(() => api.review('l1', approve: true, note: 'Lekas sembuh'))
        .thenAnswer(
          (_) async =>
              detail(leaveJson(status: 'approved', note: 'Lekas sembuh')),
        );
    await tester.pumpWidget(app(const LeaveDetailPage(id: 'l1')));
    await tester.pumpAndSettle();
    expect(find.text('Demam tinggi'), findsOneWidget);
    expect(find.text('Surat dokter 0.pdf'), findsOneWidget);

    await tester.tap(find.byKey(const Key('approve-leave')));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('review-note')),
      'Lekas sembuh',
    );
    await tester.tap(find.byKey(const Key('confirm-review')));
    await tester.pumpAndSettle();

    expect(find.text('Disetujui oleh Bu Wali'), findsOneWidget);
    expect(find.byKey(const Key('approve-leave')), findsNothing);
  });

  testWidgets('requester cancels a pending request', (tester) async {
    when(() => api.detail('l1'))
        .thenAnswer((_) async => detail(leaveJson(canCancel: true)));
    when(() => api.cancel('l1'))
        .thenAnswer((_) async => detail(leaveJson(status: 'cancelled')));
    await tester.pumpWidget(app(const LeaveDetailPage(id: 'l1')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('cancel-leave')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm-cancel')));
    await tester.pumpAndSettle();
    expect(find.text('Dibatalkan'), findsOneWidget);
    expect(find.byKey(const Key('cancel-leave')), findsNothing);
  });
}
