import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/assignment_models.dart';
import '../data/assignments_api.dart';
import 'attachment_tile.dart';

/// Bottom sheet showing a submission and grading it. Returns the graded
/// submission, or null when dismissed.
class GradeSheet extends StatefulWidget {
  const GradeSheet({
    super.key,
    required this.submission,
    required this.maxScore,
    required this.canGrade,
  });

  final Submission submission;
  final int maxScore;
  final bool canGrade;

  static Future<Submission?> show(
    BuildContext context, {
    required Submission submission,
    required int maxScore,
    required bool canGrade,
  }) => showModalBottomSheet<Submission>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    showDragHandle: true,
    // Repositories are provided above the app's navigator, so the sheet
    // route reads the same AssignmentsApi / FileTransfer.
    builder: (_) => GradeSheet(
      submission: submission,
      maxScore: maxScore,
      canGrade: canGrade,
    ),
  );

  @override
  State<GradeSheet> createState() => _GradeSheetState();
}

class _GradeSheetState extends State<GradeSheet> {
  final _form = GlobalKey<FormState>();
  late final _score = TextEditingController(
    text: widget.submission.score?.toString() ?? '',
  );
  late final _feedback = TextEditingController(
    text: widget.submission.feedback ?? '',
  );
  bool _saving = false;

  @override
  void dispose() {
    _score.dispose();
    _feedback.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    if (!_form.currentState!.validate()) return;
    final api = context.read<AssignmentsApi>();
    final navigator = Navigator.of(context);
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _saving = true);
    try {
      final graded = await api.grade(
        widget.submission.id,
        score: int.parse(_score.text),
        feedback: _feedback.text.trim().isEmpty ? null : _feedback.text.trim(),
      );
      navigator.pop(graded);
    } on AssignmentException catch (e) {
      messenger.showSnackBar(
        SnackBar(content: Text(assignmentMessage(e.failure))),
      );
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.submission;
    final inset = MediaQuery.viewInsetsOf(context).bottom;
    final fields = Form(
      key: _form,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(s.student.name, style: Theme.of(context).textTheme.titleLarge),
          Text(
            'Dikumpulkan ${formatDateTime(s.submittedAt)}'
            '${s.isLate ? ' · Terlambat' : ''}',
          ),
          if (s.note case final note?) ...[
            const SizedBox(height: 12),
            SelectableText(note),
          ],
          for (final f in s.attachments) AttachmentTile(attachment: f),
          const SizedBox(height: 12),
          TextFormField(
            key: const Key('score'),
            controller: _score,
            enabled: widget.canGrade,
            decoration: InputDecoration(
              labelText: 'Nilai (0–${widget.maxScore})',
            ),
            keyboardType: TextInputType.number,
            inputFormatters: [FilteringTextInputFormatter.digitsOnly],
            validator: (v) {
              final n = int.tryParse(v ?? '');
              return (n == null || n < 0 || n > widget.maxScore)
                  ? 'Isi 0–${widget.maxScore}'
                  : null;
            },
          ),
          const SizedBox(height: 8),
          TextFormField(
            key: const Key('feedback'),
            controller: _feedback,
            enabled: widget.canGrade,
            decoration: const InputDecoration(
              labelText: 'Umpan balik (opsional)',
              alignLabelWithHint: true,
            ),
            minLines: 2,
            maxLines: 6,
            maxLength: 5000,
          ),
        ],
      ),
    );
    // Fields scroll; the save button stays visible above the keyboard and
    // the home indicator.
    return Padding(
      padding: EdgeInsets.only(bottom: inset),
      child: Center(
        heightFactor: 1,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 720),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Flexible(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                  child: fields,
                ),
              ),
              SafeArea(
                top: false,
                // The keyboard already covers the home indicator.
                bottom: inset == 0,
                minimum: const EdgeInsets.fromLTRB(16, 0, 16, 16),
                child: widget.canGrade
                    ? FilledButton(
                        key: const Key('save-grade'),
                        onPressed: _saving ? null : _save,
                        child: Text(_saving ? 'Menyimpan…' : 'Simpan nilai'),
                      )
                    : const SizedBox.shrink(),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
