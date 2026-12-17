/// JSON as returned by the API for assignment tests.
Map<String, Object?> assignmentJson({
  String id = 'tugas-1',
  String due = '2026-12-24T16:59:00Z',
  bool allowLate = true,
  String title = 'Latihan Bab 1: Persamaan Linear Dua Variabel',
}) => {
  'id': id,
  'class_subject_id': 'cs-1',
  'title': title,
  'description': 'Kerjakan nomor 1-10 di buku paket halaman 42.',
  'due_at': due,
  'max_score': 100,
  'allow_late': allowLate,
  'class': {'id': 'x1', 'name': 'X-1'},
  'subject': {'id': 'mtk', 'code': 'MTK', 'name': 'Matematika'},
  'teacher': {'id': 'rina', 'name': 'Rina'},
  'created_by': {'id': 'rina', 'name': 'Rina'},
  'created_at': '2026-12-17T01:00:00Z',
  'updated_at': '2026-12-17T01:00:00Z',
};

Map<String, Object?> attachmentJson({
  String id = 'file-1',
  String purpose = 'assignment',
  String name = 'Soal Bab 1 - Persamaan Linear.pdf',
}) => {
  'id': id,
  'purpose': purpose,
  'filename': name,
  'content_type': 'application/pdf',
  'size_bytes': 1572864,
  'created_at': '2026-12-17T01:00:00Z',
};

Map<String, Object?> submissionJson({
  String id = 'sub-1',
  String student = 'sari',
  String name = 'Sari Wulandari',
  bool graded = false,
  bool late = false,
}) => {
  'id': id,
  'assignment_id': 'tugas-1',
  'student': {'id': student, 'name': name},
  'status': graded ? 'graded' : 'submitted',
  'note': 'Jawaban saya ada di lampiran.',
  'submitted_at': '2026-12-18T02:00:00Z',
  'is_late': late,
  'score': graded ? 88 : null,
  'feedback': graded ? 'Bagus, langkahnya runtut.' : null,
  'graded_at': graded ? '2026-12-19T02:00:00Z' : null,
  'graded_by': graded ? {'id': 'rina', 'name': 'Rina'} : null,
  'attachments': [
    attachmentJson(id: 'file-s', purpose: 'submission', name: 'jawaban.pdf'),
  ],
};

Map<String, Object?> detailJson({
  bool staff = false,
  bool manage = false,
  Map<String, Object?>? mine,
  Map<String, Object?>? assignment,
}) => {
  'assignment': assignment ?? assignmentJson(),
  'attachments': [attachmentJson()],
  'can_manage': manage,
  'can_review': staff,
  'counts': staff ? {'students': 30, 'submitted': 12, 'graded': 4} : null,
  'my_submission': mine,
};

Map<String, Object?> summaryJson({
  String id = 'tugas-1',
  bool staff = false,
  Map<String, Object?>? mine,
}) => {
  'assignment': assignmentJson(id: id),
  'can_manage': staff,
  'counts': staff ? {'students': 30, 'submitted': 12, 'graded': 4} : null,
  'my_submission': mine,
};
