import 'package:equatable/equatable.dart';

import '../../attendance/data/attendance_models.dart'
    show PersonRef, formatDate;

/// `submissions.status`; wire values match the API.
enum SubmissionStatus {
  submitted('submitted', 'Dikumpulkan'),
  graded('graded', 'Dinilai');

  const SubmissionStatus(this.wire, this.label);

  final String wire;
  final String label;

  static SubmissionStatus fromWire(Object? value) =>
      value == 'graded' ? SubmissionStatus.graded : SubmissionStatus.submitted;
}

/// `attachments.purpose`.
enum AttachmentPurpose {
  assignment('assignment'),
  submission('submission'),
  leaveRequest('leave_request');

  const AttachmentPurpose(this.wire);

  final String wire;

  static AttachmentPurpose fromWire(Object? value) => values.firstWhere(
    (p) => p.wire == value,
    orElse: () => AttachmentPurpose.assignment,
  );
}

/// Where a student stands on one assignment (derived, for labels).
enum StudentProgress {
  notSubmitted('Belum dikumpulkan'),
  overdue('Lewat tenggat'),
  submitted('Dikumpulkan'),
  late('Terlambat'),
  graded('Dinilai');

  const StudentProgress(this.label);

  final String label;
}

DateTime _date(Object? v) => DateTime.parse(v! as String);

/// `Senin, 14 Desember 2026 · 23.59` in the device's timezone.
String formatDateTime(DateTime value) {
  final t = value.toLocal();
  String two(int n) => n.toString().padLeft(2, '0');
  return '${formatDate(t)} · ${two(t.hour)}.${two(t.minute)}';
}

/// `1,5 MB`.
String formatBytes(int bytes) {
  if (bytes < 1024) return '$bytes B';
  const units = ['KB', 'MB', 'GB'];
  var value = bytes / 1024;
  var unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  final text = value >= 10 || value == value.roundToDouble()
      ? value.toStringAsFixed(0)
      : value.toStringAsFixed(1).replaceAll('.', ',');
  return '$text ${units[unit]}';
}

class Attachment extends Equatable {
  const Attachment({
    required this.id,
    required this.purpose,
    required this.filename,
    required this.contentType,
    required this.sizeBytes,
  });

  factory Attachment.fromJson(Map<String, Object?> json) => Attachment(
    id: json['id']! as String,
    purpose: AttachmentPurpose.fromWire(json['purpose']),
    filename: json['filename']! as String,
    contentType: json['content_type']! as String,
    sizeBytes: (json['size_bytes']! as num).toInt(),
  );

  final String id;
  final AttachmentPurpose purpose;
  final String filename;
  final String contentType;
  final int sizeBytes;

  @override
  List<Object?> get props => [id, purpose, filename, contentType, sizeBytes];
}

List<Attachment> _attachments(Object? json) => [
  for (final a in (json as List<Object?>? ?? const []))
    Attachment.fromJson(a! as Map<String, Object?>),
];

/// A request to send straight to object storage (never with the API token).
class PresignedRequest extends Equatable {
  const PresignedRequest({
    required this.method,
    required this.url,
    required this.headers,
    required this.expiresAt,
  });

  factory PresignedRequest.fromJson(Map<String, Object?> json) =>
      PresignedRequest(
        method: json['method']! as String,
        url: json['url']! as String,
        headers: {
          for (final e
              in (json['headers'] as Map<String, Object?>? ?? const {}).entries)
            e.key: e.value! as String,
        },
        expiresAt: _date(json['expires_at']),
      );

  final String method;
  final String url;
  final Map<String, String> headers;
  final DateTime expiresAt;

  @override
  List<Object?> get props => [method, url, headers, expiresAt];
}

class UploadTicket {
  const UploadTicket(this.attachment, this.upload);

  factory UploadTicket.fromJson(Map<String, Object?> json) => UploadTicket(
    Attachment.fromJson(json['attachment']! as Map<String, Object?>),
    PresignedRequest.fromJson(json['upload']! as Map<String, Object?>),
  );

  final Attachment attachment;
  final PresignedRequest upload;
}

/// A class subject the teacher can create assignments for.
class TeachingItem extends Equatable {
  const TeachingItem({
    required this.id,
    required this.className,
    required this.subjectName,
  });

  factory TeachingItem.fromJson(Map<String, Object?> json) => TeachingItem(
    id: json['id']! as String,
    className: (json['class']! as Map<String, Object?>)['name']! as String,
    subjectName: (json['subject']! as Map<String, Object?>)['name']! as String,
  );

  final String id;
  final String className;
  final String subjectName;

  String get label => '$subjectName · Kelas $className';

  @override
  List<Object?> get props => [id, className, subjectName];
}

class Assignment extends Equatable {
  const Assignment({
    required this.id,
    required this.classSubjectId,
    required this.title,
    required this.description,
    required this.dueAt,
    required this.maxScore,
    required this.allowLate,
    required this.className,
    required this.subjectName,
    required this.teacherName,
  });

  factory Assignment.fromJson(Map<String, Object?> json) => Assignment(
    id: json['id']! as String,
    classSubjectId: json['class_subject_id']! as String,
    title: json['title']! as String,
    description: json['description'] as String?,
    dueAt: _date(json['due_at']),
    maxScore: (json['max_score']! as num).toInt(),
    allowLate: json['allow_late'] as bool? ?? true,
    className: (json['class']! as Map<String, Object?>)['name']! as String,
    subjectName: (json['subject']! as Map<String, Object?>)['name']! as String,
    teacherName: PersonRef.fromJson(json['teacher'])?.name,
  );

  final String id;
  final String classSubjectId;
  final String title;
  final String? description;
  final DateTime dueAt;
  final int maxScore;
  final bool allowLate;
  final String className;
  final String subjectName;
  final String? teacherName;

  bool isPastDue(DateTime now) => now.isAfter(dueAt);

  @override
  List<Object?> get props => [
    id,
    classSubjectId,
    title,
    description,
    dueAt,
    maxScore,
    allowLate,
    className,
    subjectName,
    teacherName,
  ];
}

class SubmissionCounts extends Equatable {
  const SubmissionCounts(this.students, this.submitted, this.graded);

  static SubmissionCounts? fromJson(Object? json) {
    if (json is! Map<String, Object?>) return null;
    int n(String k) => (json[k]! as num).toInt();
    return SubmissionCounts(n('students'), n('submitted'), n('graded'));
  }

  final int students;
  final int submitted;
  final int graded;

  @override
  List<Object?> get props => [students, submitted, graded];
}

class SubmissionBrief extends Equatable {
  const SubmissionBrief({
    required this.id,
    required this.status,
    required this.isLate,
    this.score,
  });

  static SubmissionBrief? fromJson(Object? json) {
    if (json is! Map<String, Object?>) return null;
    return SubmissionBrief(
      id: json['id']! as String,
      status: SubmissionStatus.fromWire(json['status']),
      isLate: json['is_late'] as bool? ?? false,
      score: (json['score'] as num?)?.toInt(),
    );
  }

  final String id;
  final SubmissionStatus status;
  final bool isLate;
  final int? score;

  @override
  List<Object?> get props => [id, status, isLate, score];
}

StudentProgress progressOf({
  required SubmissionStatus? status,
  required bool isLate,
  required DateTime dueAt,
  required DateTime now,
}) => switch (status) {
  SubmissionStatus.graded => StudentProgress.graded,
  SubmissionStatus.submitted when isLate => StudentProgress.late,
  SubmissionStatus.submitted => StudentProgress.submitted,
  null when now.isAfter(dueAt) => StudentProgress.overdue,
  null => StudentProgress.notSubmitted,
};

class AssignmentSummary extends Equatable {
  const AssignmentSummary({
    required this.assignment,
    required this.canManage,
    this.counts,
    this.mySubmission,
  });

  factory AssignmentSummary.fromJson(Map<String, Object?> json) =>
      AssignmentSummary(
        assignment: Assignment.fromJson(
          json['assignment']! as Map<String, Object?>,
        ),
        canManage: json['can_manage'] as bool? ?? false,
        counts: SubmissionCounts.fromJson(json['counts']),
        mySubmission: SubmissionBrief.fromJson(json['my_submission']),
      );

  final Assignment assignment;
  final bool canManage;
  final SubmissionCounts? counts;
  final SubmissionBrief? mySubmission;

  StudentProgress progress(DateTime now) => progressOf(
    status: mySubmission?.status,
    isLate: mySubmission?.isLate ?? false,
    dueAt: assignment.dueAt,
    now: now,
  );

  @override
  List<Object?> get props => [assignment, canManage, counts, mySubmission];
}

class AssignmentPage extends Equatable {
  const AssignmentPage(this.items, this.nextCursor);

  factory AssignmentPage.fromJson(Map<String, Object?> json) => AssignmentPage([
    for (final i in json['items']! as List<Object?>)
      AssignmentSummary.fromJson(i! as Map<String, Object?>),
  ], json['next_cursor'] as String?);

  final List<AssignmentSummary> items;
  final String? nextCursor;

  @override
  List<Object?> get props => [items, nextCursor];
}

class Submission extends Equatable {
  const Submission({
    required this.id,
    required this.assignmentId,
    required this.student,
    required this.status,
    required this.submittedAt,
    required this.isLate,
    this.note,
    this.score,
    this.feedback,
    this.gradedByName,
    this.attachments = const [],
  });

  static Submission? maybe(Object? json) =>
      json is Map<String, Object?> ? Submission.fromJson(json) : null;

  factory Submission.fromJson(Map<String, Object?> json) => Submission(
    id: json['id']! as String,
    assignmentId: json['assignment_id']! as String,
    student: PersonRef.fromJson(json['student'])!,
    status: SubmissionStatus.fromWire(json['status']),
    note: json['note'] as String?,
    submittedAt: _date(json['submitted_at']),
    isLate: json['is_late'] as bool? ?? false,
    score: (json['score'] as num?)?.toInt(),
    feedback: json['feedback'] as String?,
    gradedByName: PersonRef.fromJson(json['graded_by'])?.name,
    attachments: _attachments(json['attachments']),
  );

  final String id;
  final String assignmentId;
  final PersonRef student;
  final SubmissionStatus status;
  final String? note;
  final DateTime submittedAt;
  final bool isLate;
  final int? score;
  final String? feedback;
  final String? gradedByName;
  final List<Attachment> attachments;

  bool get isGraded => status == SubmissionStatus.graded;

  @override
  List<Object?> get props => [
    id,
    assignmentId,
    student,
    status,
    note,
    submittedAt,
    isLate,
    score,
    feedback,
    gradedByName,
    attachments,
  ];
}

class AssignmentDetail extends Equatable {
  const AssignmentDetail({
    required this.assignment,
    required this.attachments,
    required this.canManage,
    required this.canReview,
    this.counts,
    this.mySubmission,
  });

  factory AssignmentDetail.fromJson(Map<String, Object?> json) =>
      AssignmentDetail(
        assignment: Assignment.fromJson(
          json['assignment']! as Map<String, Object?>,
        ),
        attachments: _attachments(json['attachments']),
        canManage: json['can_manage'] as bool? ?? false,
        canReview: json['can_review'] as bool? ?? false,
        counts: SubmissionCounts.fromJson(json['counts']),
        mySubmission: Submission.maybe(json['my_submission']),
      );

  final Assignment assignment;
  final List<Attachment> attachments;
  final bool canManage;
  final bool canReview;
  final SubmissionCounts? counts;
  final Submission? mySubmission;

  /// Whether the (student) caller may submit now.
  bool canSubmit(DateTime now) =>
      !canReview &&
      !(mySubmission?.isGraded ?? false) &&
      (assignment.allowLate || !assignment.isPastDue(now));

  StudentProgress progress(DateTime now) => progressOf(
    status: mySubmission?.status,
    isLate: mySubmission?.isLate ?? false,
    dueAt: assignment.dueAt,
    now: now,
  );

  @override
  List<Object?> get props => [
    assignment,
    attachments,
    canManage,
    canReview,
    counts,
    mySubmission,
  ];
}

class SubmissionRosterEntry extends Equatable {
  const SubmissionRosterEntry(this.student, this.submission);

  factory SubmissionRosterEntry.fromJson(Map<String, Object?> json) =>
      SubmissionRosterEntry(
        PersonRef.fromJson(json['student'])!,
        Submission.maybe(json['submission']),
      );

  final PersonRef student;
  final Submission? submission;

  @override
  List<Object?> get props => [student, submission];
}

/// Fields of the create/edit form.
class AssignmentDraft extends Equatable {
  const AssignmentDraft({
    this.classSubjectId,
    required this.title,
    this.description,
    required this.dueAt,
    required this.maxScore,
    required this.allowLate,
    required this.attachmentIds,
  });

  final String? classSubjectId;
  final String title;
  final String? description;
  final DateTime dueAt;
  final int maxScore;
  final bool allowLate;
  final List<String> attachmentIds;

  Map<String, Object?> toJson() => {
    'class_subject_id': ?classSubjectId,
    'title': title,
    'description': description,
    'due_at': dueAt.toUtc().toIso8601String(),
    'max_score': maxScore,
    'allow_late': allowLate,
    'attachment_ids': attachmentIds,
  };

  @override
  List<Object?> get props => [
    classSubjectId,
    title,
    description,
    dueAt,
    maxScore,
    allowLate,
    attachmentIds,
  ];
}
