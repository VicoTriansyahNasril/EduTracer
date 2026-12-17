import 'dart:typed_data';

import 'package:edutracer/features/assignments/data/assignment_models.dart';
import 'package:edutracer/features/assignments/data/assignments_api.dart';
import 'package:edutracer/features/assignments/data/file_transfer.dart';
import 'package:edutracer/features/assignments/presentation/assignment_detail_page.dart';
import 'package:edutracer/features/assignments/presentation/assignment_form_page.dart';
import 'package:edutracer/features/assignments/presentation/assignments_page.dart';
import 'package:edutracer/features/assignments/presentation/submission_form_page.dart';
import 'package:edutracer/features/assignments/presentation/submissions_page.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/layout.dart';
import 'assignment_fixtures.dart';

class _MockApi extends Mock implements AssignmentsApi {}

class _MockTransfer extends Mock implements FileTransfer {}

class _Picker implements FilePickerSource {
  @override
  Future<List<PickedFile>> pick() async => [
    PickedFile(
      name: 'jawaban-akhir.pdf',
      bytes: Uint8List(2048),
      contentType: 'application/pdf',
    ),
  ];
}

final _now = DateTime.utc(2026, 12, 18, 3);

void main() {
  late _MockApi api;
  late _MockTransfer transfer;

  setUpAll(() {
    registerFallbackValue(AttachmentPurpose.assignment);
    registerFallbackValue(Attachment.fromJson(attachmentJson()));
    registerFallbackValue(
      PickedFile(name: 'x', bytes: Uint8List(0), contentType: 'x'),
    );
    registerFallbackValue(
      AssignmentDraft(
        title: 'x',
        dueAt: DateTime(2026),
        maxScore: 1,
        allowLate: true,
        attachmentIds: const [],
      ),
    );
  });

  setUp(() {
    api = _MockApi();
    transfer = _MockTransfer();
    when(() => transfer.picker).thenReturn(_Picker());
  });

  Widget app(Widget home) => MultiRepositoryProvider(
    providers: [
      RepositoryProvider<AssignmentsApi>.value(value: api),
      RepositoryProvider<FileTransfer>.value(value: transfer),
    ],
    child: MaterialApp(home: home),
  );

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
  }

  void stubDetail(Map<String, Object?> json) =>
      when(() => api.detail('tugas-1'))
          .thenAnswer((_) async => AssignmentDetail.fromJson(json));

  group('list', () {
    void stubList({required bool staff}) => when(() => api.list()).thenAnswer(
      (_) async => AssignmentPage([
        for (var i = 0; i < 12; i++)
          AssignmentSummary.fromJson(
            summaryJson(
              id: 't$i',
              staff: staff,
              mine: i.isEven && !staff
                  ? {
                      'id': 's$i',
                      'status': 'graded',
                      'submitted_at': '2026-12-18T02:00:00Z',
                      'is_late': false,
                      'score': 90,
                    }
                  : null,
            ),
          ),
      ], null),
    );

    testWidgets('teacher sees counts and a create button', (tester) async {
      stubList(staff: true);
      await tester.pumpWidget(
        app(AssignmentsPage(role: SchoolRole.teacher, now: _now)),
      );
      await settle(tester);
      expect(find.text('Tugas'), findsOneWidget);
      expect(find.text('12/30'), findsWidgets);
      expect(find.text('Buat tugas'), findsOneWidget);
    });

    testWidgets('student sees progress per assignment', (tester) async {
      stubList(staff: false);
      await tester.pumpWidget(
        app(AssignmentsPage(role: SchoolRole.student, now: _now)),
      );
      await settle(tester);
      expect(find.text('Tugas Saya'), findsOneWidget);
      expect(find.text('Dinilai'), findsWidgets);
      expect(find.text('Belum dikumpulkan'), findsWidgets);
      expect(find.text('Buat tugas'), findsNothing);
    });

    for (final device in devices) {
      testWidgets('list fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        stubList(staff: true);
        await tester.pumpWidget(
          app(AssignmentsPage(role: SchoolRole.teacher, now: _now)),
        );
        await settle(tester);
        expectNoOverflow(tester);
        expectAboveHomeIndicator(
          tester,
          find.byType(FloatingActionButton),
          device,
        );
        expectInsideSafeArea(tester, find.byType(ListView), device);
      });
    }
  });

  group('detail', () {
    testWidgets('a parent sees the child view read only, without files', (
      tester,
    ) async {
      when(() => api.detail('tugas-1', studentId: 'c1'))
          .thenAnswer((_) async => AssignmentDetail.fromJson(detailJson()));
      await tester.pumpWidget(
        app(AssignmentDetailPage(id: 'tugas-1', now: _now, studentId: 'c1')),
      );
      await settle(tester);
      expect(find.text('Matematika · Kelas X-1'), findsOneWidget);
      expect(find.text('Pengumpulan anak'), findsOneWidget);
      expect(find.text('Soal Bab 1 - Persamaan Linear.pdf'), findsNothing);
      expect(find.byKey(const Key('submit')), findsNothing);
    });

    testWidgets('student without submission can submit', (tester) async {
      stubDetail(detailJson());
      await tester.pumpWidget(
        app(AssignmentDetailPage(id: 'tugas-1', now: _now)),
      );
      await settle(tester);
      expect(find.text('Matematika · Kelas X-1'), findsOneWidget);
      expect(find.text('Soal Bab 1 - Persamaan Linear.pdf'), findsOneWidget);
      expect(find.text('Belum dikumpulkan'), findsOneWidget);
      expect(find.byKey(const Key('submit')), findsOneWidget);
      expect(find.byTooltip('Ubah tugas'), findsNothing);
    });

    testWidgets('graded student sees the score and cannot resubmit', (
      tester,
    ) async {
      stubDetail(detailJson(mine: submissionJson(graded: true)));
      await tester.pumpWidget(
        app(AssignmentDetailPage(id: 'tugas-1', now: _now)),
      );
      await settle(tester);
      await tester.scrollUntilVisible(
        find.text('Nilai 88/100'),
        100,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Bagus, langkahnya runtut.'), findsOneWidget);
      expect(find.byKey(const Key('submit')), findsNothing);
    });

    testWidgets('teacher opens submissions and can edit or delete', (
      tester,
    ) async {
      stubDetail(detailJson(staff: true, manage: true));
      when(() => api.delete('tugas-1')).thenAnswer((_) async {});
      await tester.pumpWidget(
        app(AssignmentDetailPage(id: 'tugas-1', now: _now)),
      );
      await settle(tester);
      expect(find.text('12 dari 30 siswa mengumpulkan'), findsOneWidget);
      expect(find.byKey(const Key('open-submissions')), findsOneWidget);
      await tester.tap(find.byTooltip('Hapus tugas'));
      await settle(tester);
      await tester.tap(find.widgetWithText(FilledButton, 'Hapus'));
      await settle(tester);
      verify(() => api.delete('tugas-1')).called(1);
    });

    testWidgets('opening an attachment uses the file transfer', (tester) async {
      stubDetail(detailJson());
      when(() => transfer.open(any())).thenAnswer((_) async {});
      await tester.pumpWidget(
        app(AssignmentDetailPage(id: 'tugas-1', now: _now)),
      );
      await settle(tester);
      await tester.tap(find.text('Soal Bab 1 - Persamaan Linear.pdf'));
      await settle(tester);
      verify(() => transfer.open(any())).called(1);
    });

    for (final device in devices) {
      for (final (label, json, key) in [
        ('student', detailJson(mine: submissionJson()), const Key('submit')),
        (
          'teacher',
          detailJson(staff: true, manage: true),
          const Key('open-submissions'),
        ),
      ]) {
        testWidgets('$label detail fits a ${device.name}', (tester) async {
          useDevice(tester, device);
          stubDetail(json);
          await tester.pumpWidget(
            app(AssignmentDetailPage(id: 'tugas-1', now: _now)),
          );
          await settle(tester);
          expectNoOverflow(tester);
          expectAboveHomeIndicator(tester, find.byKey(key), device);
          expectInsideSafeArea(tester, find.byKey(key), device);
        });
      }
    }
  });

  group('form', () {
    void stubTargets() => when(() => api.myClassSubjects()).thenAnswer(
      (_) async => const [
        TeachingItem(id: 'cs-1', className: 'X-1', subjectName: 'Matematika'),
      ],
    );

    testWidgets('creates an assignment with an uploaded file', (tester) async {
      stubTargets();
      when(() => transfer.upload(any(), any())).thenAnswer(
        (_) async =>
            Attachment.fromJson(attachmentJson(name: 'jawaban-akhir.pdf')),
      );
      when(() => api.create(any())).thenAnswer(
        (_) async =>
            AssignmentDetail.fromJson(detailJson(staff: true, manage: true)),
      );
      await tester.pumpWidget(app(AssignmentFormPage(now: _now)));
      await settle(tester);
      await tester.enterText(find.byKey(const Key('title')), 'Latihan Bab 2');
      await tester.scrollUntilVisible(
        find.text('Tambah lampiran'),
        100,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.tap(find.text('Tambah lampiran'));
      await settle(tester);
      expect(find.text('jawaban-akhir.pdf'), findsOneWidget);
      await tester.tap(find.byKey(const Key('save-assignment')));
      await settle(tester);
      final draft =
          verify(() => api.create(captureAny())).captured.single
              as AssignmentDraft;
      expect(draft.classSubjectId, 'cs-1', reason: 'single target preselected');
      expect(draft.title, 'Latihan Bab 2');
      expect(draft.maxScore, 100);
      expect(draft.attachmentIds, ['file-1']);
      expect(draft.dueAt.isAfter(_now), isTrue);
    });

    testWidgets('requires a title', (tester) async {
      stubTargets();
      await tester.pumpWidget(app(AssignmentFormPage(now: _now)));
      await settle(tester);
      await tester.tap(find.byKey(const Key('save-assignment')));
      await settle(tester);
      expect(find.text('Wajib diisi'), findsOneWidget);
      verifyNever(() => api.create(any()));
    });

    for (final device in devices) {
      testWidgets('form fits a ${device.name}, also with the keyboard open', (
        tester,
      ) async {
        useDevice(tester, device);
        stubTargets();
        await tester.pumpWidget(app(AssignmentFormPage(now: _now)));
        await settle(tester);
        expectNoOverflow(tester);
        expectAboveHomeIndicator(
          tester,
          find.byKey(const Key('save-assignment')),
          device,
        );

        await tester.scrollUntilVisible(
          find.byKey(const Key('max-score')),
          100,
          scrollable: find.byType(Scrollable).first,
        );
        withKeyboard(tester, height: device.size.height * 0.4);
        await tester.showKeyboard(find.byKey(const Key('max-score')));
        await settle(tester);
        expectNoOverflow(tester);
        // The focused field scrolls above the keyboard.
        await tester.ensureVisible(find.byKey(const Key('max-score')));
        await settle(tester);
        expect(
          tester.getRect(find.byKey(const Key('max-score'))).bottom,
          lessThanOrEqualTo(device.size.height * 0.6),
        );
      });
    }
  });

  group('submission form', () {
    testWidgets('submits a note and a file', (tester) async {
      stubDetail(detailJson());
      when(() => transfer.upload(any(), any())).thenAnswer(
        (_) async => Attachment.fromJson(
          attachmentJson(
            id: 'file-s',
            purpose: 'submission',
            name: 'jawaban-akhir.pdf',
          ),
        ),
      );
      when(
        () => api.submit(
          any(),
          note: any(named: 'note'),
          attachmentIds: any(named: 'attachmentIds'),
        ),
      ).thenAnswer((_) async => Submission.fromJson(submissionJson()));
      await tester.pumpWidget(app(const SubmissionFormPage(id: 'tugas-1')));
      await settle(tester);
      await tester.enterText(
        find.byKey(const Key('note')),
        'Sudah saya kerjakan',
      );
      await tester.tap(find.text('Tambah lampiran'));
      await settle(tester);
      verify(() => transfer.upload(AttachmentPurpose.submission, any()))
          .called(1);
      await tester.tap(find.byKey(const Key('send-submission')));
      await settle(tester);
      verify(
        () => api.submit(
          'tugas-1',
          note: 'Sudah saya kerjakan',
          attachmentIds: ['file-s'],
        ),
      ).called(1);
    });

    testWidgets('empty submissions are not sent', (tester) async {
      stubDetail(detailJson());
      await tester.pumpWidget(app(const SubmissionFormPage(id: 'tugas-1')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('send-submission')));
      await settle(tester);
      expect(find.text('Isi catatan atau lampirkan file.'), findsOneWidget);
    });

    for (final device in devices) {
      testWidgets('submission form fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        stubDetail(detailJson(mine: submissionJson()));
        await tester.pumpWidget(app(const SubmissionFormPage(id: 'tugas-1')));
        await settle(tester);
        expectNoOverflow(tester);
        expectAboveHomeIndicator(
          tester,
          find.byKey(const Key('send-submission')),
          device,
        );
        withKeyboard(tester, height: device.size.height * 0.4);
        await tester.showKeyboard(find.byKey(const Key('note')));
        await settle(tester);
        expectNoOverflow(tester);
      });
    }
  });

  group('submissions', () {
    void stubRoster() {
      stubDetail(detailJson(staff: true, manage: true));
      when(() => api.submissions('tugas-1')).thenAnswer(
        (_) async => [
          SubmissionRosterEntry.fromJson({
            'student': {'id': 'sari', 'name': 'Sari Wulandari'},
            'submission': submissionJson(),
          }),
          SubmissionRosterEntry.fromJson({
            'student': {'id': 'tono', 'name': 'Tono Prasetyo Nugroho'},
            'submission': null,
          }),
        ],
      );
    }

    testWidgets('teacher grades a submission', (tester) async {
      stubRoster();
      when(() => api.grade('sub-1', score: 90, feedback: 'Rapi')).thenAnswer(
        (_) async => Submission.fromJson(submissionJson(graded: true)),
      );
      await tester.pumpWidget(app(SubmissionsPage(id: 'tugas-1', now: _now)));
      await settle(tester);
      expect(find.text('1 dari 2 siswa mengumpulkan'), findsOneWidget);
      expect(find.text('Belum dikumpulkan'), findsOneWidget);
      await tester.tap(find.text('Sari Wulandari'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('score')), '90');
      await tester.enterText(find.byKey(const Key('feedback')), 'Rapi');
      await tester.ensureVisible(find.byKey(const Key('save-grade')));
      await tester.tap(find.byKey(const Key('save-grade')));
      await tester.pumpAndSettle();
      verify(() => api.grade('sub-1', score: 90, feedback: 'Rapi')).called(1);
      expect(find.text('Dinilai'), findsOneWidget);
    });

    testWidgets('rejects a score above the maximum', (tester) async {
      stubRoster();
      await tester.pumpWidget(app(SubmissionsPage(id: 'tugas-1', now: _now)));
      await settle(tester);
      await tester.tap(find.text('Sari Wulandari'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('score')), '101');
      await tester.ensureVisible(find.byKey(const Key('save-grade')));
      await tester.tap(find.byKey(const Key('save-grade')));
      await tester.pumpAndSettle();
      expect(find.text('Isi 0–100'), findsOneWidget);
    });

    for (final device in devices) {
      testWidgets('roster and grade sheet fit a ${device.name}', (
        tester,
      ) async {
        useDevice(tester, device);
        stubRoster();
        await tester.pumpWidget(app(SubmissionsPage(id: 'tugas-1', now: _now)));
        await settle(tester);
        expectNoOverflow(tester);
        expectInsideSafeArea(tester, find.byType(ListView), device);
        await tester.tap(find.text('Sari Wulandari'));
        await tester.pumpAndSettle();
        expectNoOverflow(tester);
        expectAboveHomeIndicator(
          tester,
          find.byKey(const Key('save-grade')),
          device,
        );
        withKeyboard(tester, height: device.size.height * 0.4);
        await tester.showKeyboard(find.byKey(const Key('score')));
        await tester.pumpAndSettle();
        expectNoOverflow(tester);
        // Save stays above the keyboard.
        expect(
          tester.getRect(find.byKey(const Key('save-grade'))).bottom,
          lessThanOrEqualTo(device.size.height * 0.6),
        );
      });
    }
  });
}
