import 'package:equatable/equatable.dart';

import '../../assignments/data/assignment_models.dart' show Attachment;
import '../../attendance/data/attendance_models.dart' show formatDate;

/// `kind` of a leave request.
enum LeaveKind {
  sick('sick', 'Sakit'),
  excused('excused', 'Izin'),
  other('other', 'Lainnya');

  const LeaveKind(this.wire, this.label);

  final String wire;
  final String label;

  static LeaveKind fromWire(Object? value) =>
      values.firstWhere((k) => k.wire == value, orElse: () => LeaveKind.other);
}

/// `status` of a leave request.
enum LeaveStatus {
  pending('pending', 'Menunggu'),
  approved('approved', 'Disetujui'),
  rejected('rejected', 'Ditolak'),
  cancelled('cancelled', 'Dibatalkan');

  const LeaveStatus(this.wire, this.label);

  final String wire;
  final String label;

  static LeaveStatus fromWire(Object? value) => values.firstWhere(
    (s) => s.wire == value,
    orElse: () => LeaveStatus.pending,
  );
}

DateTime _date(Object? value) => DateTime.parse(value! as String);

String _wireDate(DateTime d) =>
    '${d.year.toString().padLeft(4, '0')}-${d.month.toString().padLeft(2, '0')}'
    '-${d.day.toString().padLeft(2, '0')}';

/// `Senin, 14 Desember 2026` or `Senin, 14 Desember 2026 – Rabu, 16 …`.
String formatRange(DateTime start, DateTime end) => start == end
    ? formatDate(start)
    : '${formatDate(start)} – ${formatDate(end)}';

class LeaveRequest extends Equatable {
  const LeaveRequest({
    required this.id,
    required this.studentId,
    required this.studentName,
    required this.kind,
    required this.startsOn,
    required this.endsOn,
    required this.days,
    required this.reason,
    required this.status,
    required this.createdAt,
    this.className,
    this.requestedBy,
    this.reviewedBy,
    this.reviewedAt,
    this.reviewNote,
    this.attachmentCount = 0,
    this.canCancel = false,
    this.canReview = false,
  });

  factory LeaveRequest.fromJson(Map<String, Object?> json) {
    String? name(Object? ref) =>
        (ref as Map<String, Object?>?)?['name'] as String?;
    final student = json['student']! as Map<String, Object?>;
    return LeaveRequest(
      id: json['id']! as String,
      studentId: student['id']! as String,
      studentName: student['name']! as String,
      className: name(json['class']),
      requestedBy: name(json['requested_by']),
      kind: LeaveKind.fromWire(json['kind']),
      startsOn: _date(json['starts_on']),
      endsOn: _date(json['ends_on']),
      days: (json['days']! as num).toInt(),
      reason: json['reason']! as String,
      status: LeaveStatus.fromWire(json['status']),
      reviewedBy: name(json['reviewed_by']),
      reviewedAt: json['reviewed_at'] == null
          ? null
          : DateTime.parse(json['reviewed_at']! as String),
      reviewNote: json['review_note'] as String?,
      createdAt: DateTime.parse(json['created_at']! as String),
      attachmentCount: (json['attachment_count'] as num?)?.toInt() ?? 0,
      canCancel: json['can_cancel'] == true,
      canReview: json['can_review'] == true,
    );
  }

  final String id;
  final String studentId;
  final String studentName;
  final String? className;
  final String? requestedBy;
  final LeaveKind kind;
  final DateTime startsOn;
  final DateTime endsOn;
  final int days;
  final String reason;
  final LeaveStatus status;
  final String? reviewedBy;
  final DateTime? reviewedAt;
  final String? reviewNote;
  final DateTime createdAt;
  final int attachmentCount;
  final bool canCancel;
  final bool canReview;

  String get range => formatRange(startsOn, endsOn);

  @override
  List<Object?> get props => [id, status, canCancel, canReview, reviewNote];
}

class LeaveRequestDetail extends Equatable {
  const LeaveRequestDetail(this.request, this.attachments);

  factory LeaveRequestDetail.fromJson(Map<String, Object?> json) =>
      LeaveRequestDetail(
        LeaveRequest.fromJson(json['request']! as Map<String, Object?>),
        [
          for (final a in json['attachments']! as List<Object?>)
            Attachment.fromJson(a! as Map<String, Object?>),
        ],
      );

  final LeaveRequest request;
  final List<Attachment> attachments;

  @override
  List<Object?> get props => [request, attachments];
}

class LeaveRequestPage {
  const LeaveRequestPage(this.items, this.nextCursor);

  factory LeaveRequestPage.fromJson(Map<String, Object?> json) =>
      LeaveRequestPage([
        for (final i in json['items']! as List<Object?>)
          LeaveRequest.fromJson(i! as Map<String, Object?>),
      ], json['next_cursor'] as String?);

  final List<LeaveRequest> items;
  final String? nextCursor;
}

/// A new leave request.
class LeaveDraft {
  const LeaveDraft({
    required this.kind,
    required this.startsOn,
    required this.endsOn,
    required this.reason,
    this.studentId,
    this.attachmentIds = const [],
  });

  final String? studentId;
  final LeaveKind kind;
  final DateTime startsOn;
  final DateTime endsOn;
  final String reason;
  final List<String> attachmentIds;

  Map<String, Object?> toJson() => {
    'student_id': ?studentId,
    'kind': kind.wire,
    'starts_on': _wireDate(startsOn),
    'ends_on': _wireDate(endsOn),
    'reason': reason.trim(),
    'attachment_ids': attachmentIds,
  };
}
