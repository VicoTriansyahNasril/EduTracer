import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../data/assignment_models.dart';
import '../data/assignments_api.dart';
import 'assignments_page.dart' show ProgressChip;
import 'attachment_tile.dart';
import 'grade_sheet.dart';

/// Every student of the class with their submission; tap to review and
/// (managers) grade.
class SubmissionsPage extends StatefulWidget {
  const SubmissionsPage({super.key, required this.id, this.now});

  final String id;
  final DateTime? now;

  @override
  State<SubmissionsPage> createState() => _SubmissionsPageState();
}

class _SubmissionsPageState extends State<SubmissionsPage> {
  AssignmentDetail? _detail;
  List<SubmissionRosterEntry> _roster = const [];
  AssignmentFailure? _error;
  bool _loading = true;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final api = context.read<AssignmentsApi>();
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final detail = api.detail(widget.id);
      final roster = api.submissions(widget.id);
      _detail = await detail;
      _roster = await roster;
    } on AssignmentException catch (e) {
      _error = e.failure;
    }
    if (mounted) setState(() => _loading = false);
  }

  Future<void> _open(Submission s) async {
    final d = _detail!;
    final graded = await GradeSheet.show(
      context,
      submission: s,
      maxScore: d.assignment.maxScore,
      canGrade: d.canManage,
    );
    if (graded != null && mounted) {
      setState(() {
        _roster = [
          for (final e in _roster)
            e.student.id == graded.student.id
                ? SubmissionRosterEntry(e.student, graded)
                : e,
        ];
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final Widget body;
    if (_loading) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_error case final error?) {
      body = AssignmentErrorView(failure: error, onRetry: _load);
    } else {
      final d = _detail!;
      final now = widget.now ?? DateTime.now();
      final submitted = _roster.where((e) => e.submission != null).length;
      body = RefreshIndicator(
        onRefresh: _load,
        child: ListView(
          children: [
            ListTile(
              title: Text(
                d.assignment.title,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
              ),
              subtitle: Text(
                '$submitted dari ${_roster.length} siswa mengumpulkan',
              ),
            ),
            const Divider(height: 1),
            if (_roster.isEmpty)
              const Padding(
                padding: EdgeInsets.all(24),
                child: Center(child: Text('Belum ada siswa di kelas ini')),
              ),
            for (final e in _roster)
              ListTile(
                title: Text(e.student.name),
                subtitle: switch (e.submission) {
                  final s? => Text(
                    s.isGraded
                        ? 'Nilai ${s.score}/${d.assignment.maxScore}'
                        : formatDateTime(s.submittedAt),
                  ),
                  null => null,
                },
                trailing: ProgressChip(
                  progress: progressOf(
                    status: e.submission?.status,
                    isLate: e.submission?.isLate ?? false,
                    dueAt: d.assignment.dueAt,
                    now: now,
                  ),
                ),
                onTap: switch (e.submission) {
                  final s? => () => _open(s),
                  null => null,
                },
              ),
          ],
        ),
      );
    }
    return Scaffold(
      appBar: AppBar(title: const Text('Pengumpulan')),
      body: ResponsiveBody(child: body),
    );
  }
}
