import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../../assignments/presentation/attachment_tile.dart' show BottomActions;
import '../data/grade_models.dart';
import '../data/grades_api.dart';
import 'grade_entry_cubit.dart';
import 'grade_widgets.dart';

/// Scores of one grade item for every student of the class. Managers edit
/// them; homeroom teachers only read.
class GradeEntryPage extends StatelessWidget {
  const GradeEntryPage({super.key, required this.id});

  final String id;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) => GradeEntryCubit(context.read<GradesApi>(), id)..load(),
    child: BlocBuilder<GradeEntryCubit, GradeEntryState>(
      builder: (context, state) => switch (state) {
        GradeEntryLoaded() => _Editor(
          key: ValueKey(state.revision),
          state: state,
        ),
        GradeEntryFailed(:final failure) => Scaffold(
          appBar: AppBar(title: const Text('Nilai')),
          body: ResponsiveBody(
            child: GradeErrorView(
              failure: failure,
              onRetry: context.read<GradeEntryCubit>().load,
            ),
          ),
        ),
        GradeEntryLoading() => Scaffold(
          appBar: AppBar(title: const Text('Nilai')),
          body: const Center(child: CircularProgressIndicator()),
        ),
      },
    ),
  );
}

enum _Action { edit, delete }

class _Editor extends StatefulWidget {
  const _Editor({super.key, required this.state});

  final GradeEntryLoaded state;

  @override
  State<_Editor> createState() => _EditorState();
}

class _EditorState extends State<_Editor> {
  final _form = GlobalKey<FormState>();
  late final Map<String, TextEditingController> _scores = {
    for (final e in widget.state.detail.roster)
      e.student.id: TextEditingController(text: e.score?.toString() ?? ''),
  };

  GradeItemDetail get _detail => widget.state.detail;

  @override
  void dispose() {
    for (final c in _scores.values) {
      c.dispose();
    }
    super.dispose();
  }

  Map<String, int?> _changes() => {
    for (final e in _detail.roster)
      if (int.tryParse(_scores[e.student.id]!.text) != e.score)
        e.student.id: int.tryParse(_scores[e.student.id]!.text),
  };

  Future<void> _run(Future<void> Function() action, String done) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await action();
      messenger.showSnackBar(SnackBar(content: Text(done)));
    } on GradeException catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(gradeMessage(e.failure))));
    }
  }

  Future<void> _save() async {
    if (!_form.currentState!.validate()) return;
    final changes = _changes();
    if (changes.isEmpty) {
      ScaffoldMessenger.of(context)
          .showSnackBar(const SnackBar(content: Text('Tidak ada perubahan.')));
      return;
    }
    await _run(
      () => context.read<GradeEntryCubit>().save(changes),
      'Nilai disimpan.',
    );
  }

  Future<void> _menu(_Action action) async {
    final cubit = context.read<GradeEntryCubit>();
    switch (action) {
      case _Action.edit:
        final saved = await context.push<bool>(
          Routes.gradeItemEdit(_detail.item.id),
        );
        if ((saved ?? false) && mounted) await cubit.load();
      case _Action.delete:
        final ok = await showDialog<bool>(
          context: context,
          builder: (context) => AlertDialog(
            title: const Text('Hapus item nilai?'),
            content: const Text(
              'Semua nilai siswa untuk item ini ikut hilang.',
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(context, false),
                child: const Text('Batal'),
              ),
              FilledButton(
                onPressed: () => Navigator.pop(context, true),
                child: const Text('Hapus'),
              ),
            ],
          ),
        );
        if (!(ok ?? false) || !mounted) return;
        final navigator = Navigator.of(context);
        final messenger = ScaffoldMessenger.of(context);
        try {
          await cubit.delete();
          navigator.pop(true);
        } on GradeException catch (e) {
          messenger.showSnackBar(
            SnackBar(content: Text(gradeMessage(e.failure))),
          );
        }
    }
  }

  @override
  Widget build(BuildContext context) {
    final item = _detail.item;
    final manage = _detail.canManage;
    final busy = widget.state.busy;
    return Scaffold(
      appBar: AppBar(
        title: Text(item.title, overflow: TextOverflow.ellipsis),
        actions: [
          if (manage && item.linked)
            IconButton(
              tooltip: 'Ambil ulang dari tugas',
              onPressed: busy
                  ? null
                  : () => _run(
                      context.read<GradeEntryCubit>().sync,
                      'Nilai diambil ulang dari tugas.',
                    ),
              icon: const Icon(Icons.sync),
            ),
          if (manage)
            PopupMenuButton<_Action>(
              tooltip: 'Menu',
              onSelected: _menu,
              itemBuilder: (_) => const [
                PopupMenuItem(value: _Action.edit, child: Text('Ubah')),
                PopupMenuItem(value: _Action.delete, child: Text('Hapus')),
              ],
            ),
        ],
      ),
      body: ResponsiveBody(
        maxWidth: kWideContentWidth,
        bottom: !manage,
        child: Form(
          key: _form,
          child: ListView(
            key: const Key('roster'),
            keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
            padding: const EdgeInsets.all(16),
            children: [
              Text(
                '${item.subjectName} · Kelas ${item.className}',
                style: Theme.of(context).textTheme.titleMedium,
              ),
              const SizedBox(height: 4),
              Text(
                '${item.kind.label} · Bobot ${item.weight} · Maks '
                '${item.maxScore} · ${item.gradedCount}/${item.studentCount} '
                'dinilai',
              ),
              if (item.linked)
                const Padding(
                  padding: EdgeInsets.only(top: 4),
                  child: Text(
                    'Terhubung ke tugas: nilai yang dinilai di tugas diambil '
                    'otomatis saat item dibuat atau diambil ulang.',
                  ),
                ),
              const SizedBox(height: 16),
              if (_detail.roster.isEmpty)
                const Text('Belum ada siswa di kelas ini.')
              else
                AdaptiveGrid(
                  children: [
                    for (final e in _detail.roster)
                      _ScoreField(
                        entry: e,
                        controller: _scores[e.student.id]!,
                        maxScore: item.maxScore,
                        enabled: manage && !busy,
                      ),
                  ],
                ),
            ],
          ),
        ),
      ),
      bottomNavigationBar: manage
          ? BottomActions(
              children: [
                FilledButton(
                  key: const Key('save-scores'),
                  onPressed: busy ? null : _save,
                  child: Text(busy ? 'Menyimpan…' : 'Simpan nilai'),
                ),
              ],
            )
          : null,
    );
  }
}

class _ScoreField extends StatelessWidget {
  const _ScoreField({
    required this.entry,
    required this.controller,
    required this.maxScore,
    required this.enabled,
  });

  final GradeEntry entry;
  final TextEditingController controller;
  final int maxScore;
  final bool enabled;

  @override
  Widget build(BuildContext context) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Expanded(
        child: Padding(
          padding: const EdgeInsets.only(top: 16),
          child: Text(entry.student.name),
        ),
      ),
      const SizedBox(width: 12),
      SizedBox(
        width: 96,
        child: TextFormField(
          key: Key('score-${entry.student.id}'),
          controller: controller,
          enabled: enabled,
          decoration: InputDecoration(hintText: '/$maxScore'),
          keyboardType: TextInputType.number,
          textInputAction: TextInputAction.next,
          inputFormatters: [
            FilteringTextInputFormatter.digitsOnly,
            LengthLimitingTextInputFormatter(4),
          ],
          validator: (v) {
            if (v == null || v.isEmpty) return null;
            final n = int.tryParse(v);
            return (n == null || n > maxScore) ? '0–$maxScore' : null;
          },
        ),
      ),
    ],
  );
}
