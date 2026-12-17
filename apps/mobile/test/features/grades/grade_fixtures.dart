Map<String, Object?> termJson({
  String id = 'tm1',
  String name = 'Semester Ganjil',
  String startsOn = '2026-07-13',
  String endsOn = '2026-12-19',
}) => {'id': id, 'name': name, 'starts_on': startsOn, 'ends_on': endsOn};

Map<String, Object?> gradeItemJson({
  String id = 'g1',
  String kind = 'quiz',
  String title = 'Kuis Bab 1',
  int weight = 1,
  int maxScore = 100,
  String? assignmentId,
  int graded = 1,
  int students = 2,
  String className = 'X-1',
  String subjectName = 'Matematika',
}) => {
  'id': id,
  'class_subject_id': 'cs1',
  'term_id': 'tm1',
  'kind': kind,
  'title': title,
  'weight': weight,
  'max_score': maxScore,
  'assignment_id': assignmentId,
  'class': {'id': 'c1', 'name': className},
  'subject': {'id': 'sb1', 'code': 'MTK', 'name': subjectName},
  'graded_count': graded,
  'student_count': students,
  'created_at': '2026-12-01T01:00:00Z',
  'updated_at': '2026-12-01T01:00:00Z',
};

Map<String, Object?> gradeDetailJson({
  bool canManage = true,
  String? assignmentId,
  List<(String, String, int?)> roster = const [
    ('st1', 'Ani', 80),
    ('st2', 'Budi', null),
  ],
  String title = 'Kuis Bab 1',
}) => {
  'item': gradeItemJson(
    assignmentId: assignmentId,
    title: title,
    students: roster.length,
    graded: roster.where((r) => r.$3 != null).length,
  ),
  'can_manage': canManage,
  'roster': [
    for (final (id, name, score) in roster)
      {
        'student': {'id': id, 'name': name},
        'score': score,
      },
  ],
};

Map<String, Object?> teachingJson({
  String id = 'cs1',
  String className = 'X-1',
  String subjectName = 'Matematika',
}) => {
  'id': id,
  'class': {'id': 'c1', 'name': className},
  'subject': {'id': 'sb1', 'code': 'MTK', 'name': subjectName},
};

Map<String, Object?> myGradesJson({
  int subjects = 2,
  String subjectName = 'Matematika',
  bool withTerm = true,
}) => {
  'terms': [
    termJson(),
    termJson(
      id: 'tm2',
      name: 'Semester Genap',
      startsOn: '2027-01-04',
      endsOn: '2027-06-19',
    ),
  ],
  'term': withTerm ? termJson() : null,
  'class': {'id': 'c1', 'name': 'X-1'},
  'subjects': [
    for (var i = 0; i < subjects; i++)
      {
        'class_subject_id': 'cs$i',
        'subject': {'id': 'sb$i', 'code': 'S$i', 'name': '$subjectName $i'},
        'teacher': {'id': 't$i', 'name': 'Rina Kartika Sari Dewi Lestari'},
        'average': 85.5,
        'items': [
          {
            'id': 'g$i',
            'kind': 'midterm',
            'title': 'Ujian Tengah Semester',
            'weight': 2,
            'max_score': 100,
            'score': 85,
          },
          {
            'id': 'h$i',
            'kind': 'quiz',
            'title': 'Kuis',
            'weight': 1,
            'max_score': 50,
            'score': null,
          },
        ],
      },
  ],
  'average': 85.5,
};

Map<String, Object?> reportCardJson({
  String id = 'r1',
  bool pdfReady = true,
  int subjects = 3,
  String? note = 'Pertahankan prestasimu.',
}) => {
  'id': id,
  'student_id': 'st1',
  'term': termJson(),
  'class': {'id': 'c1', 'name': 'X-1'},
  'status': 'published',
  'published_at': '2026-12-18T02:00:00Z',
  'pdf_ready': pdfReady,
  'data': {
    'school_name': 'SMA Negeri 1 Contoh',
    'student_name': 'Ani Wulandari',
    'class_name': 'X-1',
    'academic_year': '2026/2027',
    'term_name': 'Semester Ganjil',
    'term_starts_on': '2026-07-13',
    'term_ends_on': '2026-12-19',
    'homeroom_teacher': 'Rina',
    'subjects': [
      for (var i = 0; i < subjects; i++)
        {
          'code': 'S$i',
          'name': 'Pendidikan Kewarganegaraan $i',
          'teacher': 'Rina Kartika Sari Dewi Lestari',
          'average': 88.25,
          'items': 2,
        },
    ],
    'average': 88.25,
    'attendance': {
      'present': 40,
      'late': 2,
      'sick': 1,
      'excused': 0,
      'absent': 0,
    },
    'homeroom_note': note,
    'generated_at': '2026-12-18T02:00:00Z',
  },
};
