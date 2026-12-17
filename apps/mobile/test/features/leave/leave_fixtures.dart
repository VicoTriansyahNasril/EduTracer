Map<String, Object?> leaveJson({
  String id = 'l1',
  String status = 'pending',
  String studentName = 'Sari',
  bool canCancel = false,
  bool canReview = false,
  String reason = 'Demam tinggi',
  String? note,
}) => {
  'id': id,
  'student': {'id': 'st1', 'name': studentName},
  'class': {'id': 'k1', 'name': 'X-1'},
  'requested_by': {'id': 'p1', 'name': 'Ibu Sari'},
  'kind': 'sick',
  'starts_on': '2026-12-14',
  'ends_on': '2026-12-15',
  'days': 2,
  'reason': reason,
  'status': status,
  'reviewed_by': status == 'pending' ? null : {'id': 't1', 'name': 'Bu Wali'},
  'reviewed_at': status == 'pending' ? null : '2026-12-15T02:00:00Z',
  'review_note': note,
  'created_at': '2026-12-14T01:00:00Z',
  'attachment_count': 1,
  'can_cancel': canCancel,
  'can_review': canReview,
};

Map<String, Object?> leaveDetailJson({
  Map<String, Object?>? request,
  int files = 1,
}) => {
  'request': request ?? leaveJson(),
  'attachments': [
    for (var i = 0; i < files; i++)
      {
        'id': 'f$i',
        'purpose': 'leave_request',
        'filename': 'Surat dokter $i.pdf',
        'content_type': 'application/pdf',
        'size_bytes': 2048,
        'created_at': '2026-12-14T01:00:00Z',
      },
  ],
};
