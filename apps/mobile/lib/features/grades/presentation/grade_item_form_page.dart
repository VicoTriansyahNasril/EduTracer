import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../../assignments/presentation/attachment_tile.dart' show BottomActions;
import '../data/grade_models.dart';
import '../data/grades_api.dart';
import 'grade_widgets.dart';

/// Creates a grade item of [classSubjectId] in [termId] ([id] null) or edits
/// item [id]. Pops `true` when saved.
class GradeItemFormPage extends StatefulWidget {
  const GradeItemFormPage({
    super.key,
    this.id,
    this.classSubjectId,
    this.termId,
  }) : assert(id != null || (classSubjectId != null && termId != null));

  final String? id;
  final String? classSubjectId;
  final String? termId;

  @override
  State<GradeItemFormPage> createState() => _GradeItemFormPageState();
}

class _GradeItemFormPageState extends State<GradeItemFormPage> {
  final _form = GlobalKey<FormState>();
  final _title = TextEditingController();
  final _weight = TextEditingController(text: '1');
  final _maxScore = TextEditingController(text: '100');
  GradeKind _kind = GradeKind.quiz;
  List<AssignmentOption> _assignments = const [];
  String? _assignmentId;
  GradeFailure? _loadError;
  bool _loading = true;
  bool _saving = false;

  bool get _editing => widget.id != null;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _title.dispose();
    _weight.dispose();
    _maxScore.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final api = context.read<GradesApi>();
    if (!_loading) {
      setState(() {
        _loading = true;
        _loadError = null;
      });
    }
    try {
      if (_editing) {
        final item = (await api.detail(widget.id!)).item;
        _title.text = item.title;
        _weight.text = '${item.weight}';
        _maxScore.text = '${item.maxScore}';
        _kind = item.kind;
      } else {
        _assignments = await api.assignmentOptions(widget.classSubjectId!);
      }
    } on GradeException catch (e) {
      _loadError = e.failure;
    }
    if (mounted) setState(() => _loading = false);
  }

  void _pickAssignment(String? id) {
    setState(() {
      _assignmentId = id;
      if (id == null) return;
      final a = _assignments.firstWhere((a) => a.id == id);
      _kind = GradeKind.assignment;
      if (_title.text.trim().isEmpty) _title.text = a.title;
      _maxScore.text = '${a.maxScore}';
    });
  }

  Future<void> _save() async {
    if (!_form.currentState!.validate()) return;
    final api = context.read<GradesApi>();
    final messenger = ScaffoldMessenger.of(context);
    final draft = GradeItemDraft(
      classSubjectId: widget.classSubjectId,
      termId: widget.termId,
      assignmentId: _assignmentId,
      kind: _kind,
      title: _title.text.trim(),
      weight: int.parse(_weight.text),
      maxScore: int.parse(_maxScore.text),
    );
    setState(() => _saving = true);
    try {
      if (_editing) {
        await api.update(widget.id!, draft);
      } else {
        await api.create(draft);
      }
      if (mounted) Navigator.of(context).pop(true);
    } on GradeException catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(gradeMessage(e.failure))));
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final Widget body;
    if (_loading) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_loadError case final error?) {
      body = GradeErrorView(failure: error, onRetry: _load);
    } else {
      body = _fields();
    }
    return Scaffold(
      appBar: AppBar(
        title: Text(_editing ? 'Ubah Item Nilai' : 'Item Nilai Baru'),
      ),
      body: ResponsiveBody(bottom: false, child: body),
      bottomNavigationBar: _loading || _loadError != null
          ? null
          : BottomActions(
              children: [
                FilledButton(
                  key: const Key('save-grade-item'),
                  onPressed: _saving ? null : _save,
                  child: Text(_saving ? 'Menyimpan…' : 'Simpan'),
                ),
              ],
            ),
    );
  }

  Widget _fields() => Form(
    key: _form,
    child: ListView(
      keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
      padding: const EdgeInsets.all(16),
      children: [
        if (!_editing && _assignments.isNotEmpty) ...[
          DropdownButtonFormField<String?>(
            key: const Key('assignment'),
            isExpanded: true,
            initialValue: _assignmentId,
            decoration: const InputDecoration(
              labelText: 'Ambil nilai dari tugas (opsional)',
            ),
            items: [
              const DropdownMenuItem(child: Text('Tanpa tugas')),
              for (final a in _assignments)
                DropdownMenuItem(
                  value: a.id,
                  child: Text(a.title, overflow: TextOverflow.ellipsis),
                ),
            ],
            onChanged: _pickAssignment,
          ),
          const SizedBox(height: 12),
        ],
        DropdownButtonFormField<GradeKind>(
          key: ValueKey('kind-$_kind'),
          isExpanded: true,
          initialValue: _kind,
          decoration: const InputDecoration(labelText: 'Jenis'),
          items: [
            for (final k in GradeKind.values)
              DropdownMenuItem(value: k, child: Text(k.label)),
          ],
          onChanged: (k) => setState(() => _kind = k ?? _kind),
        ),
        const SizedBox(height: 12),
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
          key: const Key('weight'),
          controller: _weight,
          decoration: const InputDecoration(
            labelText: 'Bobot',
            helperText: 'Bobot dalam rata-rata mapel (1–100)',
            helperMaxLines: 2,
          ),
          keyboardType: TextInputType.number,
          inputFormatters: [FilteringTextInputFormatter.digitsOnly],
          validator: (v) {
            final n = int.tryParse(v ?? '');
            return (n == null || n < 1 || n > 100) ? 'Isi 1–100' : null;
          },
        ),
        const SizedBox(height: 12),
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
      ],
    ),
  );
}
