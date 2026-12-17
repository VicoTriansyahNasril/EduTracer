import 'package:equatable/equatable.dart';

import '../../attendance/data/attendance_models.dart' show PersonRef;

/// `grade_items.kind`; wire values match the API.
enum GradeKind {
  assignment('assignment', 'Tugas'),
  quiz('quiz', 'Kuis'),
  midterm('midterm', 'UTS'),
  finalExam('final', 'UAS');

  const GradeKind(this.wire, this.label);

  final String wire;
  final String label;

  static GradeKind fromWire(Object? wire) =>
      values.firstWhere((k) => k.wire == wire, orElse: () => quiz);
}

/// `report_cards.status`.
enum ReportCardStatus {
  draft('draft', 'Draf'),
  published('published', 'Terbit');

  const ReportCardStatus(this.wire, this.label);

  final String wire;
  final String label;

  static ReportCardStatus fromWire(Object? wire) =>
      wire == 'published' ? published : draft;
}

/// Indonesian decimal with at most two digits: `85,5`, `90`.
String formatScore(num value) {
  final fixed = value.toStringAsFixed(2);
  final trimmed = fixed.contains('.')
      ? fixed.replaceFirst(RegExp(r'\.?0+$'), '')
      : fixed;
  return trimmed.replaceAll('.', ',');
}

/// `formatScore`, or an em dash when nothing is graded yet.
String formatAverage(num? value) => value == null ? '—' : formatScore(value);

DateTime _day(Object? v) => DateTime.parse(v! as String);

Map<String, Object?> _map(Object? v) => v! as Map<String, Object?>;

class TermRef extends Equatable {
  const TermRef({
    required this.id,
    required this.name,
    required this.startsOn,
    required this.endsOn,
  });

  factory TermRef.fromJson(Map<String, Object?> json) => TermRef(
    id: json['id']! as String,
    name: json['name']! as String,
    startsOn: _day(json['starts_on']),
    endsOn: _day(json['ends_on']),
  );

  final String id;
  final String name;
  final DateTime startsOn;
  final DateTime endsOn;

  /// True when [today] falls inside the term.
  bool contains(DateTime today) {
    final d = DateTime(today.year, today.month, today.day);
    return !d.isBefore(startsOn) && !d.isAfter(endsOn);
  }

  @override
  List<Object?> get props => [id, name, startsOn, endsOn];
}

/// The term containing [today], else the last one that started, else the
/// first.
TermRef? currentTerm(List<TermRef> terms, DateTime today) {
  if (terms.isEmpty) return null;
  for (final t in terms) {
    if (t.contains(today)) return t;
  }
  final started = terms.where((t) => !t.startsOn.isAfter(today)).toList();
  return started.isEmpty ? terms.first : started.last;
}

class GradeItem extends Equatable {
  const GradeItem({
    required this.id,
    required this.classSubjectId,
    required this.termId,
    required this.kind,
    required this.title,
    required this.weight,
    required this.maxScore,
    required this.assignmentId,
    required this.className,
    required this.subjectName,
    required this.gradedCount,
    required this.studentCount,
  });

  factory GradeItem.fromJson(Map<String, Object?> json) => GradeItem(
    id: json['id']! as String,
    classSubjectId: json['class_subject_id']! as String,
    termId: json['term_id']! as String,
    kind: GradeKind.fromWire(json['kind']),
    title: json['title']! as String,
    weight: json['weight']! as int,
    maxScore: json['max_score']! as int,
    assignmentId: json['assignment_id'] as String?,
    className: _map(json['class'])['name']! as String,
    subjectName: _map(json['subject'])['name']! as String,
    gradedCount: json['graded_count'] as int? ?? 0,
    studentCount: json['student_count'] as int? ?? 0,
  );

  final String id;
  final String classSubjectId;
  final String termId;
  final GradeKind kind;
  final String title;
  final int weight;
  final int maxScore;
  final String? assignmentId;
  final String className;
  final String subjectName;
  final int gradedCount;
  final int studentCount;

  bool get linked => assignmentId != null;

  @override
  List<Object?> get props => [
    id,
    classSubjectId,
    termId,
    kind,
    title,
    weight,
    maxScore,
    assignmentId,
    className,
    subjectName,
    gradedCount,
    studentCount,
  ];
}

class GradeEntry extends Equatable {
  const GradeEntry(this.student, this.score);

  factory GradeEntry.fromJson(Map<String, Object?> json) =>
      GradeEntry(PersonRef.fromJson(json['student'])!, json['score'] as int?);

  final PersonRef student;
  final int? score;

  @override
  List<Object?> get props => [student, score];
}

class GradeItemDetail extends Equatable {
  const GradeItemDetail({
    required this.item,
    required this.canManage,
    required this.roster,
  });

  factory GradeItemDetail.fromJson(Map<String, Object?> json) =>
      GradeItemDetail(
        item: GradeItem.fromJson(_map(json['item'])),
        canManage: json['can_manage'] as bool? ?? false,
        roster: [
          for (final e in json['roster']! as List<Object?>)
            GradeEntry.fromJson(_map(e)),
        ],
      );

  final GradeItem item;
  final bool canManage;
  final List<GradeEntry> roster;

  @override
  List<Object?> get props => [item, canManage, roster];
}

/// Fields of a new or edited grade item. Class subject, term and the linked
/// assignment are fixed after creation.
class GradeItemDraft extends Equatable {
  const GradeItemDraft({
    this.classSubjectId,
    this.termId,
    this.assignmentId,
    required this.kind,
    required this.title,
    required this.weight,
    required this.maxScore,
  });

  final String? classSubjectId;
  final String? termId;
  final String? assignmentId;
  final GradeKind kind;
  final String title;
  final int weight;
  final int maxScore;

  Map<String, Object?> toCreateJson() => {
    'class_subject_id': classSubjectId,
    'term_id': termId,
    'kind': kind.wire,
    'title': title,
    'weight': weight,
    'max_score': maxScore,
    'assignment_id': ?assignmentId,
  };

  Map<String, Object?> toUpdateJson() => {
    'kind': kind.wire,
    'title': title,
    'weight': weight,
    'max_score': maxScore,
  };

  @override
  List<Object?> get props => [
    classSubjectId,
    termId,
    assignmentId,
    kind,
    title,
    weight,
    maxScore,
  ];
}

/// An assignment of a class subject that a grade item may import from.
class AssignmentOption extends Equatable {
  const AssignmentOption(this.id, this.title, this.maxScore);

  final String id;
  final String title;
  final int maxScore;

  @override
  List<Object?> get props => [id, title, maxScore];
}

class MyGradeItem extends Equatable {
  const MyGradeItem({
    required this.id,
    required this.kind,
    required this.title,
    required this.weight,
    required this.maxScore,
    required this.score,
  });

  factory MyGradeItem.fromJson(Map<String, Object?> json) => MyGradeItem(
    id: json['id']! as String,
    kind: GradeKind.fromWire(json['kind']),
    title: json['title']! as String,
    weight: json['weight']! as int,
    maxScore: json['max_score']! as int,
    score: json['score'] as int?,
  );

  final String id;
  final GradeKind kind;
  final String title;
  final int weight;
  final int maxScore;
  final int? score;

  @override
  List<Object?> get props => [id, kind, title, weight, maxScore, score];
}

class SubjectGrades extends Equatable {
  const SubjectGrades({
    required this.classSubjectId,
    required this.subjectName,
    required this.teacher,
    required this.average,
    required this.items,
  });

  factory SubjectGrades.fromJson(Map<String, Object?> json) => SubjectGrades(
    classSubjectId: json['class_subject_id']! as String,
    subjectName: _map(json['subject'])['name']! as String,
    teacher: PersonRef.fromJson(json['teacher'])?.name,
    average: (json['average'] as num?)?.toDouble(),
    items: [
      for (final i in json['items']! as List<Object?>)
        MyGradeItem.fromJson(_map(i)),
    ],
  );

  final String classSubjectId;
  final String subjectName;
  final String? teacher;
  final double? average;
  final List<MyGradeItem> items;

  @override
  List<Object?> get props => [
    classSubjectId,
    subjectName,
    teacher,
    average,
    items,
  ];
}

class MyGrades extends Equatable {
  const MyGrades({
    required this.terms,
    required this.term,
    required this.className,
    required this.subjects,
    required this.average,
  });

  factory MyGrades.fromJson(Map<String, Object?> json) => MyGrades(
    terms: [
      for (final t in json['terms']! as List<Object?>)
        TermRef.fromJson(_map(t)),
    ],
    term: json['term'] == null ? null : TermRef.fromJson(_map(json['term'])),
    className: (json['class'] as Map<String, Object?>?)?['name'] as String?,
    subjects: [
      for (final s in json['subjects']! as List<Object?>)
        SubjectGrades.fromJson(_map(s)),
    ],
    average: (json['average'] as num?)?.toDouble(),
  );

  final List<TermRef> terms;
  final TermRef? term;
  final String? className;
  final List<SubjectGrades> subjects;
  final double? average;

  @override
  List<Object?> get props => [terms, term, className, subjects, average];
}

class ReportCardSubject extends Equatable {
  const ReportCardSubject({
    required this.name,
    required this.teacher,
    required this.average,
  });

  factory ReportCardSubject.fromJson(Map<String, Object?> json) =>
      ReportCardSubject(
        name: json['name']! as String,
        teacher: json['teacher'] as String?,
        average: (json['average'] as num?)?.toDouble(),
      );

  final String name;
  final String? teacher;
  final double? average;

  @override
  List<Object?> get props => [name, teacher, average];
}

class AttendanceCounts extends Equatable {
  const AttendanceCounts({
    this.present = 0,
    this.late = 0,
    this.sick = 0,
    this.excused = 0,
    this.absent = 0,
  });

  factory AttendanceCounts.fromJson(Map<String, Object?> json) =>
      AttendanceCounts(
        present: json['present'] as int? ?? 0,
        late: json['late'] as int? ?? 0,
        sick: json['sick'] as int? ?? 0,
        excused: json['excused'] as int? ?? 0,
        absent: json['absent'] as int? ?? 0,
      );

  final int present;
  final int late;
  final int sick;
  final int excused;
  final int absent;

  /// Indonesian labels with counts, in report-card order.
  List<(String, int)> get rows => [
    ('Hadir', present),
    ('Terlambat', late),
    ('Sakit', sick),
    ('Izin', excused),
    ('Alpa', absent),
  ];

  @override
  List<Object?> get props => [present, late, sick, excused, absent];
}

/// The frozen content of a published report card.
class ReportCardData extends Equatable {
  const ReportCardData({
    required this.schoolName,
    required this.studentName,
    required this.className,
    required this.academicYear,
    required this.termName,
    required this.homeroomTeacher,
    required this.subjects,
    required this.average,
    required this.attendance,
    required this.homeroomNote,
  });

  factory ReportCardData.fromJson(Map<String, Object?> json) => ReportCardData(
    schoolName: json['school_name']! as String,
    studentName: json['student_name']! as String,
    className: json['class_name']! as String,
    academicYear: json['academic_year']! as String,
    termName: json['term_name']! as String,
    homeroomTeacher: json['homeroom_teacher'] as String?,
    subjects: [
      for (final s in json['subjects']! as List<Object?>)
        ReportCardSubject.fromJson(_map(s)),
    ],
    average: (json['average'] as num?)?.toDouble(),
    attendance: AttendanceCounts.fromJson(_map(json['attendance'])),
    homeroomNote: json['homeroom_note'] as String?,
  );

  final String schoolName;
  final String studentName;
  final String className;
  final String academicYear;
  final String termName;
  final String? homeroomTeacher;
  final List<ReportCardSubject> subjects;
  final double? average;
  final AttendanceCounts attendance;
  final String? homeroomNote;

  @override
  List<Object?> get props => [
    schoolName,
    studentName,
    className,
    academicYear,
    termName,
    homeroomTeacher,
    subjects,
    average,
    attendance,
    homeroomNote,
  ];
}

class ReportCard extends Equatable {
  const ReportCard({
    required this.id,
    required this.studentId,
    required this.term,
    required this.className,
    required this.status,
    required this.publishedAt,
    required this.pdfReady,
    required this.data,
  });

  factory ReportCard.fromJson(Map<String, Object?> json) => ReportCard(
    id: json['id']! as String,
    studentId: json['student_id']! as String,
    term: TermRef.fromJson(_map(json['term'])),
    className: _map(json['class'])['name']! as String,
    status: ReportCardStatus.fromWire(json['status']),
    publishedAt: json['published_at'] == null
        ? null
        : DateTime.parse(json['published_at']! as String),
    pdfReady: json['pdf_ready'] as bool? ?? false,
    data: json['data'] == null
        ? null
        : ReportCardData.fromJson(_map(json['data'])),
  );

  final String id;
  final String studentId;
  final TermRef term;
  final String className;
  final ReportCardStatus status;
  final DateTime? publishedAt;
  final bool pdfReady;
  final ReportCardData? data;

  @override
  List<Object?> get props => [
    id,
    studentId,
    term,
    className,
    status,
    publishedAt,
    pdfReady,
    data,
  ];
}
