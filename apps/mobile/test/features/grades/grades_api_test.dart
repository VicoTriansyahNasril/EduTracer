import 'package:dio/dio.dart';
import 'package:edutracer/features/assignments/data/file_transfer.dart';
import 'package:edutracer/features/grades/data/grade_models.dart';
import 'package:edutracer/features/grades/data/grades_api.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';
import 'grade_fixtures.dart';

class _Opener implements UrlOpener {
  final opened = <Uri>[];

  @override
  Future<bool> open(Uri uri) async {
    opened.add(uri);
    return true;
  }
}

void main() {
  late FakeAdapter adapter;
  late GradesApi api;
  late _Opener opener;

  void respond(FakeResponder responder) {
    adapter = FakeAdapter(responder);
    opener = _Opener();
    api = GradesApi(
      Dio(BaseOptions(baseUrl: 'http://api.test'))..httpClientAdapter = adapter,
      opener: opener,
    );
  }

  Future<GradeFailure> failureOf(Future<Object?> future) async {
    try {
      await future;
    } on GradeException catch (e) {
      return e.failure;
    }
    fail('expected GradeException');
  }

  test('scores and averages format the Indonesian way', () {
    expect(formatScore(85.5), '85,5');
    expect(formatScore(90), '90');
    expect(formatScore(88.25), '88,25');
    expect(formatAverage(null), '—');
  });

  test('the current term is the one containing today', () {
    final terms = [
      TermRef.fromJson(termJson()),
      TermRef.fromJson(
        termJson(id: 'tm2', startsOn: '2027-01-04', endsOn: '2027-06-19'),
      ),
    ];
    expect(currentTerm(terms, DateTime(2026, 12, 19))!.id, 'tm1');
    expect(currentTerm(terms, DateTime(2026, 12, 28))!.id, 'tm1');
    expect(currentTerm(terms, DateTime(2027, 3, 1))!.id, 'tm2');
    expect(currentTerm(terms, DateTime(2026, 1, 1))!.id, 'tm1');
    expect(currentTerm(const [], DateTime(2026, 1, 1)), isNull);
  });

  test('models parse grade items, own grades and report cards', () {
    final d = GradeItemDetail.fromJson(gradeDetailJson(assignmentId: 'a1'));
    expect(d.item.kind, GradeKind.quiz);
    expect(d.item.linked, isTrue);
    expect(d.roster.last.score, isNull);

    final mine = MyGrades.fromJson(myGradesJson());
    expect(mine.terms, hasLength(2));
    expect(mine.subjects.first.items.first.kind, GradeKind.midterm);
    expect(mine.subjects.first.teacher, 'Rina Kartika Sari Dewi Lestari');
    expect(mine.average, 85.5);

    final card = ReportCard.fromJson(reportCardJson());
    expect(card.status, ReportCardStatus.published);
    expect(card.data!.attendance.rows.first, ('Hadir', 40));
    expect(card.data!.subjects, hasLength(3));
    expect(GradeKind.fromWire('final'), GradeKind.finalExam);
  });

  test('creates items with the assignment link and saves scores', () async {
    respond((o) async => FakeResponse(201, gradeDetailJson()));
    await api.create(
      const GradeItemDraft(
        classSubjectId: 'cs1',
        termId: 'tm1',
        assignmentId: 'a1',
        kind: GradeKind.assignment,
        title: 'Tugas 1',
        weight: 2,
        maxScore: 50,
      ),
    );
    expect(adapter.seen.single.path, '/v1/grade-items');
    expect(adapter.seen.single.body, {
      'class_subject_id': 'cs1',
      'term_id': 'tm1',
      'kind': 'assignment',
      'title': 'Tugas 1',
      'weight': 2,
      'max_score': 50,
      'assignment_id': 'a1',
    });

    respond((o) async => FakeResponse(200, gradeDetailJson()));
    await api.saveScores('g1', {'st1': 90, 'st2': null});
    expect(adapter.seen.single.method, 'PUT');
    expect(adapter.seen.single.path, '/v1/grade-items/g1/grades');
    expect(adapter.seen.single.body, {
      'grades': [
        {'student_id': 'st1', 'score': 90},
        {'student_id': 'st2', 'score': null},
      ],
    });

    respond((o) async => FakeResponse(200, gradeDetailJson()));
    await api.update(
      'g1',
      const GradeItemDraft(
        kind: GradeKind.quiz,
        title: 'Kuis',
        weight: 1,
        maxScore: 100,
      ),
    );
    expect(
      (adapter.seen.single.body! as Map).keys,
      unorderedEquals(['kind', 'title', 'weight', 'max_score']),
    );
  });

  test('lists items with term filter and own grades by term', () async {
    respond((o) async {
      if (o.path == '/v1/grade-items') {
        expect(o.queryParameters, {
          'class_subject_id': 'cs1',
          'term_id': 'tm1',
        });
        return FakeResponse(200, [gradeItemJson()]);
      }
      expect(o.queryParameters, {'term_id': 'tm2'});
      return FakeResponse(200, myGradesJson());
    });
    expect(await api.items('cs1', termId: 'tm1'), hasLength(1));
    expect((await api.myGrades(termId: 'tm2')).subjects, hasLength(2));
  });

  test('no active year means no terms', () async {
    respond((o) async => FakeResponse(404, problem('not-found', 404)));
    expect(await api.activeTerms(), isEmpty);
  });

  test('maps problem slugs to failures', () async {
    for (final (slug, status, failure) in [
      ('score-out-of-range', 400, GradeFailure.scoreOutOfRange),
      ('not-enrolled', 400, GradeFailure.notEnrolled),
      ('assignment-already-linked', 409, GradeFailure.assignmentLinked),
      ('score-above-max', 409, GradeFailure.scoreAboveMax),
      ('pdf-not-ready', 409, GradeFailure.pdfNotReady),
      ('storage-not-configured', 503, GradeFailure.storageUnavailable),
      ('insufficient-role', 403, GradeFailure.forbidden),
      ('not-found', 404, GradeFailure.notFound),
    ]) {
      respond((o) async => FakeResponse(status, problem(slug, status)));
      expect(await failureOf(api.detail('g1')), failure, reason: slug);
    }
  });

  test('opens the presigned report card download', () async {
    respond(
      (o) async => const FakeResponse(200, {
        'method': 'GET',
        'url': 'http://s3.test/rapot.pdf?X-Amz-Signature=x',
        'headers': <String, String>{},
        'expires_at': '2026-12-18T03:00:00Z',
      }),
    );
    await api.openReportCard('r1');
    expect(adapter.seen.single.path, '/v1/report-cards/r1/download');
    expect(opener.opened.single.host, 's3.test');
  });
}
