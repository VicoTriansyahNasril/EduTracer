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

import '../../support/layout.dart';
import 'grade_fixtures.dart';

class _MockApi extends Mock implements GradesApi {}

/// Safe-area and responsive checks of the grade and report card screens on
/// every test device; two columns from 700 px.
void main() {
  late _MockApi api;

  setUp(() => api = _MockApi());

  Future<void> pump(WidgetTester tester, Widget page) async {
    await tester.pumpWidget(
      RepositoryProvider<GradesApi>.value(
        value: api,
        child: MaterialApp(home: page),
      ),
    );
    await tester.pumpAndSettle();
  }

  bool wide(TestDevice d) =>
      d.size.width - d.padding.left - d.padding.right >= 700;

  final roster = [
    for (var i = 0; i < 30; i++)
      (
        'st$i',
        'Siswa Bernama Sangat Panjang Sekali Nomor $i',
        i.isEven ? 90 : null,
      ),
  ];

  for (final device in devices) {
    testWidgets('gradebook fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.myClassSubjects()).thenAnswer(
        (_) async => [
          TeachingItem.fromJson(
            teachingJson(
              subjectName: 'Pendidikan Kewarganegaraan dan Pancasila',
            ),
          ),
        ],
      );
      when(() => api.activeTerms())
          .thenAnswer((_) async => [TermRef.fromJson(termJson())]);
      when(() => api.items('cs1', termId: 'tm1')).thenAnswer(
        (_) async => [
          for (var i = 0; i < 12; i++)
            GradeItem.fromJson(
              gradeItemJson(
                id: 'g$i',
                title: 'Ulangan Harian Bab $i Persamaan',
              ),
            ),
        ],
      );
      await pump(tester, GradebookPage(today: DateTime(2026, 12, 17)));
      expectNoOverflow(tester);
      expectInsideSafeArea(
        tester,
        find.byKey(const Key('class-subject')),
        device,
      );
      expectAboveHomeIndicator(
        tester,
        find.byType(FloatingActionButton),
        device,
      );
      final last = find.text('Ulangan Harian Bab 11 Persamaan');
      await tester.scrollUntilVisible(
        last,
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, last, device);
    });

    testWidgets('grade entry fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.detail('g1')).thenAnswer(
        (_) async => GradeItemDetail.fromJson(
          gradeDetailJson(
            roster: roster,
            assignmentId: 'a1',
            title: 'Ulangan Harian Bab 1 Persamaan dan Pertidaksamaan Linear',
          ),
        ),
      );
      await pump(tester, const GradeEntryPage(id: 'g1'));
      expectNoOverflow(tester);
      final save = find.byKey(const Key('save-scores'));
      expectAboveHomeIndicator(tester, save, device);
      expectInsideSafeArea(tester, save, device);

      await tester.scrollUntilVisible(
        find.byKey(const Key('score-st1')),
        100,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      final a = tester.getRect(find.byKey(const Key('score-st0')));
      final b = tester.getRect(find.byKey(const Key('score-st1')));
      if (wide(device)) {
        expect(a.top, b.top, reason: 'two columns');
      } else {
        expect(b.top, greaterThan(a.top), reason: 'one column');
      }

      final lastField = find.byKey(const Key('score-st29'));
      await tester.scrollUntilVisible(
        lastField,
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, lastField, device);
      expect(
        tester.getRect(lastField).bottom,
        lessThanOrEqualTo(tester.getRect(save).top),
        reason: 'last field not hidden by the save bar',
      );
    });

    testWidgets('grade item form fits a ${device.name} with the keyboard', (
      tester,
    ) async {
      useDevice(tester, device);
      when(() => api.assignmentOptions('cs1')).thenAnswer(
        (_) async => const [
          AssignmentOption('a1', 'Latihan Bab 2 dengan judul yang panjang', 50),
        ],
      );
      await pump(
        tester,
        const GradeItemFormPage(classSubjectId: 'cs1', termId: 'tm1'),
      );
      expectNoOverflow(tester);
      final save = find.byKey(const Key('save-grade-item'));
      expectAboveHomeIndicator(tester, save, device);

      final max = find.byKey(const Key('max-score'));
      await tester.scrollUntilVisible(
        max,
        100,
        scrollable: find.byType(Scrollable).first,
      );
      withKeyboard(tester, height: device.size.height * 0.4);
      await tester.showKeyboard(max);
      await tester.pumpAndSettle();
      expectNoOverflow(tester);
      await tester.ensureVisible(max);
      await tester.pumpAndSettle();
      expect(
        tester.getRect(max).bottom,
        lessThanOrEqualTo(device.size.height * 0.6),
        reason: 'field above the keyboard',
      );
    });

    testWidgets('my grades fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.myGrades(termId: any(named: 'termId'))).thenAnswer(
        (_) async => MyGrades.fromJson(
          myGradesJson(
            subjects: 8,
            subjectName: 'Pendidikan Kewarganegaraan dan Pancasila',
          ),
        ),
      );
      await pump(tester, const MyGradesPage());
      expectNoOverflow(tester);
      final first = find.text('Pendidikan Kewarganegaraan dan Pancasila 0');
      final second = find.text('Pendidikan Kewarganegaraan dan Pancasila 1');
      await tester.scrollUntilVisible(
        first,
        100,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, first, device);
      if (wide(device)) {
        expect(tester.getRect(first).top, tester.getRect(second).top);
      }
      final last = find.text('Pendidikan Kewarganegaraan dan Pancasila 7');
      await tester.scrollUntilVisible(
        last,
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, last, device);
    });

    testWidgets('report cards fit a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.reportCards()).thenAnswer(
        (_) async => [
          for (var i = 0; i < 6; i++)
            ReportCard.fromJson(reportCardJson(id: 'r$i')),
        ],
      );
      await pump(tester, const ReportCardsPage());
      expectNoOverflow(tester);
      expectInsideSafeArea(
        tester,
        find.text('Semester Ganjil · Kelas X-1').first,
        device,
      );
    });

    testWidgets('report card fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.reportCard('r1')).thenAnswer(
        (_) async => ReportCard.fromJson(
          reportCardJson(subjects: 14, note: 'Catatan panjang. ' * 20),
        ),
      );
      await pump(tester, const ReportCardPage(id: 'r1'));
      expectNoOverflow(tester);
      final download = find.byKey(const Key('download-report-card'));
      expectAboveHomeIndicator(tester, download, device);
      expectInsideSafeArea(tester, download, device);
      expectInsideSafeArea(tester, find.text('Ani Wulandari'), device);
      if (wide(device)) {
        expect(
          tester.getRect(find.text('Nilai per mapel')).top,
          tester.getRect(find.text('Kehadiran')).top,
          reason: 'two columns',
        );
      }
      final note = find.text('Catatan wali kelas');
      await tester.scrollUntilVisible(
        note,
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, note, device);
    });
  }
}
