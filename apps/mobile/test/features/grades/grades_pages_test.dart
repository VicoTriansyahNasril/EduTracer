import 'package:edutracer/features/assignments/data/assignment_models.dart';
import 'package:edutracer/features/grades/data/grade_models.dart';
import 'package:edutracer/features/grades/data/grades_api.dart';
import 'package:edutracer/features/grades/presentation/grade_entry_page.dart';
import 'package:edutracer/features/grades/presentation/grade_item_form_page.dart';
import 'package:edutracer/features/grades/presentation/gradebook_page.dart';
import 'package:edutracer/features/grades/presentation/my_grades_page.dart';
import 'package:edutracer/features/grades/presentation/report_cards_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import 'grade_fixtures.dart';

class _MockApi extends Mock implements GradesApi {}

class _FakeDraft extends Fake implements GradeItemDraft {}

void main() {
  late _MockApi api;

  setUpAll(() => registerFallbackValue(_FakeDraft()));
  setUp(() => api = _MockApi());

  Widget app(Widget page) => RepositoryProvider<GradesApi>.value(
    value: api,
    child: MaterialApp(home: page),
  );

  group('gradebook', () {
    testWidgets('lists items of the current term with graded counts', (
      tester,
    ) async {
      when(() => api.myClassSubjects())
          .thenAnswer((_) async => [TeachingItem.fromJson(teachingJson())]);
      when(() => api.activeTerms()).thenAnswer(
        (_) async => [
          TermRef.fromJson(termJson()),
          TermRef.fromJson(
            termJson(id: 'tm2', name: 'Semester Genap', startsOn: '2027-01-04'),
          ),
        ],
      );
      when(() => api.items('cs1', termId: 'tm1')).thenAnswer(
        (_) async => [GradeItem.fromJson(gradeItemJson(assignmentId: 'a1'))],
      );
      await tester.pumpWidget(
        app(GradebookPage(today: DateTime(2026, 12, 17))),
      );
      await tester.pumpAndSettle();
      expect(find.text('Kuis Bab 1'), findsOneWidget);
      expect(find.text('1/2'), findsOneWidget);
      expect(find.textContaining('dari tugas'), findsOneWidget);
      expect(find.text('Semester Ganjil'), findsOneWidget);
      expect(find.text('Tambah item nilai'), findsOneWidget);
    });

    testWidgets('explains when the teacher teaches nothing', (tester) async {
      when(() => api.myClassSubjects()).thenAnswer((_) async => []);
      when(() => api.activeTerms()).thenAnswer((_) async => []);
      await tester.pumpWidget(app(const GradebookPage()));
      await tester.pumpAndSettle();
      expect(find.textContaining('belum mengampu'), findsOneWidget);
      expect(find.text('Tambah item nilai'), findsNothing);
    });
  });

  group('grade entry', () {
    testWidgets('saves only changed scores', (tester) async {
      when(() => api.detail('g1'))
          .thenAnswer((_) async => GradeItemDetail.fromJson(gradeDetailJson()));
      when(() => api.saveScores('g1', any())).thenAnswer(
        (_) async => GradeItemDetail.fromJson(
          gradeDetailJson(
            roster: const [('st1', 'Ani', 80), ('st2', 'Budi', 75)],
          ),
        ),
      );
      await tester.pumpWidget(app(const GradeEntryPage(id: 'g1')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('score-st2')), '75');
      await tester.tap(find.byKey(const Key('save-scores')));
      await tester.pumpAndSettle();
      verify(() => api.saveScores('g1', {'st2': 75})).called(1);
      expect(find.text('Nilai disimpan.'), findsOneWidget);
      expect(find.textContaining('2/2 dinilai'), findsOneWidget);
    });

    testWidgets('rejects a score above the maximum', (tester) async {
      when(() => api.detail('g1'))
          .thenAnswer((_) async => GradeItemDetail.fromJson(gradeDetailJson()));
      await tester.pumpWidget(app(const GradeEntryPage(id: 'g1')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('score-st1')), '101');
      await tester.tap(find.byKey(const Key('save-scores')));
      await tester.pumpAndSettle();
      expect(find.text('0–100'), findsOneWidget);
      verifyNever(() => api.saveScores(any(), any()));
    });

    testWidgets('shows server failures and offers sync for linked items', (
      tester,
    ) async {
      when(() => api.detail('g1')).thenAnswer(
        (_) async =>
            GradeItemDetail.fromJson(gradeDetailJson(assignmentId: 'a1')),
      );
      when(() => api.sync('g1'))
          .thenThrow(const GradeException(GradeFailure.scoreAboveMax));
      await tester.pumpWidget(app(const GradeEntryPage(id: 'g1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Ambil ulang dari tugas'));
      await tester.pumpAndSettle();
      expect(
        find.text(gradeMessage(GradeFailure.scoreAboveMax)),
        findsOneWidget,
      );
    });

    testWidgets('homeroom teachers only read', (tester) async {
      when(() => api.detail('g1')).thenAnswer(
        (_) async =>
            GradeItemDetail.fromJson(gradeDetailJson(canManage: false)),
      );
      await tester.pumpWidget(app(const GradeEntryPage(id: 'g1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('save-scores')), findsNothing);
      expect(find.byTooltip('Menu'), findsNothing);
      final field = tester.widget<TextField>(
        find.descendant(
          of: find.byKey(const Key('score-st1')),
          matching: find.byType(TextField),
        ),
      );
      expect(field.enabled, isFalse);
    });
  });

  group('grade item form', () {
    testWidgets('importing an assignment fills kind, title and maximum', (
      tester,
    ) async {
      when(() => api.assignmentOptions('cs1')).thenAnswer(
        (_) async => const [AssignmentOption('a1', 'Latihan Bab 2', 50)],
      );
      when(() => api.create(any()))
          .thenAnswer((_) async => GradeItemDetail.fromJson(gradeDetailJson()));
      await tester.pumpWidget(
        app(const GradeItemFormPage(classSubjectId: 'cs1', termId: 'tm1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('assignment')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Latihan Bab 2').last);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('save-grade-item')));
      await tester.pumpAndSettle();
      final draft =
          verify(() => api.create(captureAny())).captured.single
              as GradeItemDraft;
      expect(draft.assignmentId, 'a1');
      expect(draft.kind, GradeKind.assignment);
      expect(draft.title, 'Latihan Bab 2');
      expect(draft.maxScore, 50);
      expect(draft.termId, 'tm1');
    });

    testWidgets('requires a title and a valid weight', (tester) async {
      when(() => api.assignmentOptions('cs1')).thenAnswer((_) async => []);
      await tester.pumpWidget(
        app(const GradeItemFormPage(classSubjectId: 'cs1', termId: 'tm1')),
      );
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('weight')), '0');
      await tester.tap(find.byKey(const Key('save-grade-item')));
      await tester.pumpAndSettle();
      expect(find.text('Wajib diisi'), findsOneWidget);
      expect(find.text('Isi 1–100'), findsOneWidget);
      verifyNever(() => api.create(any()));
    });

    testWidgets('edits an existing item', (tester) async {
      when(() => api.detail('g1'))
          .thenAnswer((_) async => GradeItemDetail.fromJson(gradeDetailJson()));
      when(() => api.update('g1', any()))
          .thenAnswer((_) async => GradeItemDetail.fromJson(gradeDetailJson()));
      await tester.pumpWidget(app(const GradeItemFormPage(id: 'g1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('assignment')), findsNothing);
      await tester.enterText(find.byKey(const Key('title')), 'Kuis Bab 1A');
      await tester.tap(find.byKey(const Key('save-grade-item')));
      await tester.pumpAndSettle();
      final draft =
          verify(() => api.update('g1', captureAny())).captured.single
              as GradeItemDraft;
      expect(draft.title, 'Kuis Bab 1A');
    });
  });

  group('my grades', () {
    testWidgets('shows the average, subjects and switches terms', (
      tester,
    ) async {
      when(() => api.myGrades(termId: any(named: 'termId')))
          .thenAnswer((_) async => MyGrades.fromJson(myGradesJson()));
      await tester.pumpWidget(app(const MyGradesPage()));
      await tester.pumpAndSettle();
      expect(find.text('85,5'), findsNWidgets(3));
      expect(find.text('Matematika 0'), findsOneWidget);
      expect(find.text('85/100'), findsNWidgets(2));
      expect(find.text('—'), findsNWidgets(2), reason: 'ungraded quiz');
      await tester.tap(find.text('Semester Genap'));
      await tester.pumpAndSettle();
      verify(() => api.myGrades(termId: 'tm2')).called(1);
    });

    testWidgets('explains when there is no term', (tester) async {
      when(() => api.myGrades(termId: any(named: 'termId'))).thenAnswer(
        (_) async => MyGrades.fromJson(myGradesJson(withTerm: false)),
      );
      await tester.pumpWidget(app(const MyGradesPage()));
      await tester.pumpAndSettle();
      expect(find.textContaining('Belum ada semester'), findsOneWidget);
    });
  });

  group('report cards', () {
    testWidgets('lists published cards', (tester) async {
      when(() => api.reportCards())
          .thenAnswer((_) async => [ReportCard.fromJson(reportCardJson())]);
      await tester.pumpWidget(app(const ReportCardsPage()));
      await tester.pumpAndSettle();
      expect(find.text('Semester Ganjil · Kelas X-1'), findsOneWidget);
      expect(find.textContaining('Rata-rata 88,25'), findsOneWidget);
    });

    testWidgets('explains an empty list', (tester) async {
      when(() => api.reportCards()).thenAnswer((_) async => []);
      await tester.pumpWidget(app(const ReportCardsPage()));
      await tester.pumpAndSettle();
      expect(find.textContaining('Belum ada rapot'), findsOneWidget);
    });

    testWidgets('shows the snapshot and downloads the PDF', (tester) async {
      when(() => api.reportCard('r1'))
          .thenAnswer((_) async => ReportCard.fromJson(reportCardJson()));
      when(() => api.openReportCard('r1'))
          .thenThrow(const GradeException(GradeFailure.pdfNotReady));
      await tester.pumpWidget(app(const ReportCardPage(id: 'r1')));
      await tester.pumpAndSettle();
      expect(find.text('Ani Wulandari'), findsOneWidget);
      expect(find.text('Kehadiran'), findsOneWidget);
      expect(find.text('Pertahankan prestasimu.'), findsOneWidget);
      await tester.tap(find.byKey(const Key('download-report-card')));
      await tester.pumpAndSettle();
      verify(() => api.openReportCard('r1')).called(1);
      expect(find.text(gradeMessage(GradeFailure.pdfNotReady)), findsOneWidget);
    });

    testWidgets('the download waits for the PDF', (tester) async {
      when(() => api.reportCard('r1')).thenAnswer(
        (_) async => ReportCard.fromJson(reportCardJson(pdfReady: false)),
      );
      await tester.pumpWidget(app(const ReportCardPage(id: 'r1')));
      await tester.pumpAndSettle();
      expect(find.text('PDF sedang disiapkan'), findsOneWidget);
      await tester.tap(find.byKey(const Key('download-report-card')));
      verifyNever(() => api.openReportCard(any()));
    });
  });
}
