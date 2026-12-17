import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../data/assignment_models.dart';
import '../data/assignments_api.dart';
import 'attachment_tile.dart';

/// Creates an assignment ([id] null) or edits one. Pops `true` when saved.
class AssignmentFormPage extends StatefulWidget {
  const AssignmentFormPage({super.key, this.id, this.now});

  final String? id;
  final DateTime? now;

  @override
  State<AssignmentFormPage> createState() => _AssignmentFormPageState();
}

class _AssignmentFormPageState extends State<AssignmentFormPage> {
  final _form = GlobalKey<FormState>();
  final _title = TextEditingController();
  final _description = TextEditingController();
  final _maxScore = TextEditingController(text: '100');
  List<TeachingItem>? _targets;
  String? _classSubjectId;
  late DateTime _dueAt;
  bool _allowLate = true;
  final List<Attachment> _files = [];
  AssignmentFailure? _loadError;
  bool _loading = true;
  bool _saving = false;

  bool get _editing => widget.id != null;

  @override
  void initState() {
    super.initState();
    final now = widget.now ?? DateTime.now();
    final tomorrow = now.add(const Duration(days: 7));
    _dueAt = DateTime(tomorrow.year, tomorrow.month, tomorrow.day, 23, 59);
    _load();
  }

  @override
  void dispose() {
    _title.dispose();
    _description.dispose();
    _maxScore.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final api = context.read<AssignmentsApi>();
    setState(() {
      _loading = true;
      _loadError = null;
    });
    try {
      if (_editing) {
        final d = await api.detail(widget.id!);
        final a = d.assignment;
        _title.text = a.title;
        _description.text = a.description ?? '';
        _maxScore.text = '${a.maxScore}';
        _dueAt = a.dueAt.toLocal();
        _allowLate = a.allowLate;
        _files
          ..clear()
          ..addAll(d.attachments);
      } else {
        final targets = await api.myClassSubjects();
        _targets = targets;
        if (targets.length == 1) _classSubjectId = targets.single.id;
      }
    } on AssignmentException catch (e) {
      _loadError = e.failure;
    }
    if (mounted) setState(() => _loading = false);
  }

  Future<void> _pickDue() async {
    final date = await showDatePicker(
      context: context,
      initialDate: _dueAt,
      firstDate: DateTime.now().subtract(const Duration(days: 365)),
      lastDate: DateTime.now().add(const Duration(days: 730)),
    );
    if (date == null || !mounted) return;
    final time = await showTimePicker(
      context: context,
      initialTime: TimeOfDay.fromDateTime(_dueAt),
    );
    if (!mounted) return;
    setState(() {
      final t = time ?? TimeOfDay.fromDateTime(_dueAt);
      _dueAt = DateTime(date.year, date.month, date.day, t.hour, t.minute);
    });
  }

  Future<void> _save() async {
    if (!_form.currentState!.validate()) return;
    final api = context.read<AssignmentsApi>();
    final messenger = ScaffoldMessenger.of(context);
    final draft = AssignmentDraft(
      classSubjectId: _classSubjectId,
      title: _title.text.trim(),
      description: _description.text.trim().isEmpty
          ? null
          : _description.text.trim(),
      dueAt: _dueAt,
      maxScore: int.parse(_maxScore.text),
      allowLate: _allowLate,
      attachmentIds: [for (final f in _files) f.id],
    );
    setState(() => _saving = true);
    try {
      if (_editing) {
        await api.update(widget.id!, draft);
      } else {
        await api.create(draft);
      }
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
    final title = _editing ? 'Ubah Tugas' : 'Buat Tugas';
    final Widget body;
    if (_loading) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_loadError case final error?) {
      body = AssignmentErrorView(failure: error, onRetry: _load);
    } else {
      body = _fields(context);
    }
    return Scaffold(
      appBar: AppBar(title: Text(title)),
      body: ResponsiveBody(bottom: false, child: body),
      bottomNavigationBar: _loading || _loadError != null
          ? null
          : BottomActions(
              children: [
                FilledButton(
                  key: const Key('save-assignment'),
                  onPressed: _saving ? null : _save,
                  child: Text(_saving ? 'Menyimpan…' : 'Simpan'),
                ),
              ],
            ),
    );
  }

  Widget _fields(BuildContext context) {
    final targets = _targets ?? const [];
    return Form(
      key: _form,
      child: ListView(
        keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
        padding: const EdgeInsets.all(16),
        children: [
          if (!_editing) ...[
            if (targets.isEmpty)
              const Text(
                'Anda belum mengampu mapel di tahun ajaran aktif, jadi belum '
                'bisa membuat tugas.',
              )
            else
              DropdownButtonFormField<String>(
                isExpanded: true,
                initialValue: _classSubjectId,
                decoration: const InputDecoration(labelText: 'Mapel & kelas'),
                items: [
                  for (final t in targets)
                    DropdownMenuItem(
                      value: t.id,
                      child: Text(t.label, overflow: TextOverflow.ellipsis),
                    ),
                ],
                onChanged: (v) => setState(() => _classSubjectId = v),
                validator: (v) => v == null ? 'Pilih mapel dan kelas' : null,
              ),
            const SizedBox(height: 12),
          ],
          TextFormField(
            key: const Key('title'),
            controller: _title,
            decoration: const InputDecoration(labelText: 'Judul'),
            maxLength: 200,
            textInputAction: TextInputAction.next,
            validator: (v) =>
                (v == null || v.trim().isEmpty) ? 'Wajib diisi' : null,
          ),
          const SizedBox(height: 4),
          TextFormField(
            controller: _description,
            decoration: const InputDecoration(
              labelText: 'Deskripsi (opsional)',
              alignLabelWithHint: true,
            ),
            minLines: 3,
            maxLines: 8,
            maxLength: 10000,
          ),
          const SizedBox(height: 4),
          ListTile(
            contentPadding: EdgeInsets.zero,
            leading: const Icon(Icons.event_outlined),
            title: const Text('Tenggat'),
            subtitle: Text(formatDateTime(_dueAt)),
            trailing: const Icon(Icons.edit_calendar_outlined),
            onTap: _pickDue,
          ),
          TextFormField(
            key: const Key('max-score'),
            controller: _maxScore,
            decoration: const InputDecoration(labelText: 'Nilai maksimum'),
            keyboardType: TextInputType.number,
            inputFormatters: [FilteringTextInputFormatter.digitsOnly],
            validator: (v) {
              final n = int.tryParse(v ?? '');
              return (n == null || n < 1 || n > 1000) ? 'Isi 1–1000' : null;
            },
          ),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            title: const Text('Terima pengumpulan terlambat'),
            value: _allowLate,
            onChanged: (v) => setState(() => _allowLate = v),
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
            purpose: AttachmentPurpose.assignment,
            enabled: _files.length < 10,
            onUploaded: (a) => setState(() => _files.add(a)),
          ),
        ],
      ),
    );
  }
}
