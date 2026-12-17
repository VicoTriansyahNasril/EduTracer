import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../data/assignment_models.dart';
import '../data/assignments_api.dart';
import 'attachment_tile.dart';

/// The student's submission of assignment [id]: a note and files,
/// prefilled when resubmitting. Pops `true` when submitted.
class SubmissionFormPage extends StatefulWidget {
  const SubmissionFormPage({super.key, required this.id});

  final String id;

  @override
  State<SubmissionFormPage> createState() => _SubmissionFormPageState();
}

class _SubmissionFormPageState extends State<SubmissionFormPage> {
  final _note = TextEditingController();
  final List<Attachment> _files = [];
  Assignment? _assignment;
  AssignmentFailure? _loadError;
  bool _loading = true;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _note.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final api = context.read<AssignmentsApi>();
    setState(() {
      _loading = true;
      _loadError = null;
    });
    try {
      final d = await api.detail(widget.id);
      _assignment = d.assignment;
      if (d.mySubmission case final s?) {
        _note.text = s.note ?? '';
        _files
          ..clear()
          ..addAll(s.attachments);
      }
    } on AssignmentException catch (e) {
      _loadError = e.failure;
    }
    if (mounted) setState(() => _loading = false);
  }

  Future<void> _submit() async {
    final api = context.read<AssignmentsApi>();
    final messenger = ScaffoldMessenger.of(context);
    final note = _note.text.trim();
    if (note.isEmpty && _files.isEmpty) {
      messenger.showSnackBar(
        SnackBar(
          content: Text(assignmentMessage(AssignmentFailure.emptySubmission)),
        ),
      );
      return;
    }
    setState(() => _saving = true);
    try {
      await api.submit(
        widget.id,
        note: note.isEmpty ? null : note,
        attachmentIds: [for (final f in _files) f.id],
      );
      if (mounted) Navigator.of(context).pop(true);
    } on AssignmentException catch (e) {
      messenger.showSnackBar(
        SnackBar(content: Text(assignmentMessage(e.failure))),
      );
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final Widget body;
    if (_loading) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_loadError case final error?) {
      body = AssignmentErrorView(failure: error, onRetry: _load);
    } else {
      final a = _assignment!;
      body = ListView(
        keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
        padding: const EdgeInsets.all(16),
        children: [
          Text(a.title, style: Theme.of(context).textTheme.titleMedium),
          Text('Tenggat ${formatDateTime(a.dueAt)}'),
          const SizedBox(height: 16),
          TextField(
            key: const Key('note'),
            controller: _note,
            decoration: const InputDecoration(
              labelText: 'Catatan / jawaban',
              alignLabelWithHint: true,
            ),
            minLines: 3,
            maxLines: 10,
            maxLength: 10000,
          ),
          const SizedBox(height: 8),
          Text('Lampiran', style: Theme.of(context).textTheme.titleMedium),
          for (final f in _files)
            AttachmentTile(
              attachment: f,
              onRemove: () => setState(() => _files.remove(f)),
            ),
          const SizedBox(height: 8),
          AddAttachmentButton(
            purpose: AttachmentPurpose.submission,
            enabled: _files.length < 10,
            onUploaded: (f) => setState(() => _files.add(f)),
          ),
        ],
      );
    }
    return Scaffold(
      appBar: AppBar(title: const Text('Kumpulkan Tugas')),
      body: ResponsiveBody(bottom: false, child: body),
      bottomNavigationBar: _loading || _loadError != null
          ? null
          : BottomActions(
              children: [
                FilledButton.icon(
                  key: const Key('send-submission'),
                  onPressed: _saving ? null : _submit,
                  icon: const Icon(Icons.send),
                  label: Text(_saving ? 'Mengirim…' : 'Kumpulkan'),
                ),
              ],
            ),
    );
  }
}
