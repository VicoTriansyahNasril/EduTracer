import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../../auth/data/auth_models.dart';
import '../data/guardian_models.dart';
import '../data/guardians_api.dart';
import 'children_cubit.dart';

/// Parent part of the home page: linked children as chips, the selected
/// child's shortcuts and "Tautkan anak".
class ParentHome extends StatelessWidget {
  const ParentHome({super.key});

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) => ChildrenCubit(context.read<GuardiansApi>())..load(),
    child: BlocBuilder<ChildrenCubit, ChildrenState>(
      builder: (context, state) => switch (state) {
        ChildrenLoading() => const Padding(
          padding: EdgeInsets.all(24),
          child: Center(child: CircularProgressIndicator()),
        ),
        ChildrenFailed(:final failure) => Column(
          children: [
            Text(guardianMessage(failure), textAlign: TextAlign.center),
            const SizedBox(height: 12),
            OutlinedButton(
              onPressed: context.read<ChildrenCubit>().load,
              child: const Text('Coba lagi'),
            ),
          ],
        ),
        ChildrenLoaded(:final children) when children.isEmpty => Column(
          children: [
            const Text(
              'Belum ada anak yang tertaut. Minta kode undangan ke sekolah, '
              'lalu tautkan di sini untuk melihat jadwal, kehadiran, tugas, '
              'nilai dan rapot anak.',
              textAlign: TextAlign.center,
            ),
            const SizedBox(height: 24),
            const _LinkButton(primary: true),
          ],
        ),
        ChildrenLoaded(:final children, :final selected) => _Children(
          children: children,
          selected: selected!,
        ),
      },
    ),
  );
}

class _Children extends StatelessWidget {
  const _Children({required this.children, required this.selected});

  final List<Child> children;
  final Child selected;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final id = selected.id;
    void open(String path) => context.push(Routes.forChild(path, id));
    final actions = <Widget>[
      FilledButton.icon(
        onPressed: () => open(Routes.schedule(SchoolRole.student)),
        icon: const Icon(Icons.calendar_month_outlined),
        label: const Text('Jadwal pelajaran'),
      ),
      FilledButton.tonalIcon(
        onPressed: () => open(Routes.myAttendance),
        icon: const Icon(Icons.fact_check_outlined),
        label: const Text('Kehadiran'),
      ),
      FilledButton.tonalIcon(
        onPressed: () => open(Routes.assignments(SchoolRole.student)),
        icon: const Icon(Icons.assignment_outlined),
        label: const Text('Tugas'),
      ),
      FilledButton.tonalIcon(
        onPressed: () => open(Routes.myGrades),
        icon: const Icon(Icons.grading_outlined),
        label: const Text('Nilai'),
      ),
      FilledButton.tonalIcon(
        onPressed: () => open(Routes.reportCards),
        icon: const Icon(Icons.description_outlined),
        label: const Text('Rapot'),
      ),
      FilledButton.tonalIcon(
        onPressed: () => open(Routes.leaveRequests),
        icon: const Icon(Icons.sick_outlined),
        label: const Text('Surat izin'),
      ),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          key: const Key('children'),
          spacing: 8,
          runSpacing: 8,
          alignment: WrapAlignment.center,
          children: [
            for (final c in children)
              ChoiceChip(
                label: Text(c.name, overflow: TextOverflow.ellipsis),
                selected: c.id == id,
                onSelected: (_) => context.read<ChildrenCubit>().select(c.id),
              ),
          ],
        ),
        const SizedBox(height: 12),
        Text(
          [
            '${selected.relationship.label} dari ${selected.name}',
            if (selected.className case final cls?) 'Kelas $cls',
          ].join(' · '),
          textAlign: TextAlign.center,
          style: theme.textTheme.bodyMedium,
        ),
        const SizedBox(height: 16),
        AdaptiveGrid(children: actions),
        const SizedBox(height: 16),
        const _LinkButton(primary: false),
      ],
    );
  }
}

class _LinkButton extends StatelessWidget {
  const _LinkButton({required this.primary});

  final bool primary;

  Future<void> _link(BuildContext context) async {
    final cubit = context.read<ChildrenCubit>();
    final child = await context.push<Child>(Routes.linkChild);
    if (child != null) await cubit.load(select: child.id);
  }

  @override
  Widget build(BuildContext context) => primary
      ? FilledButton.icon(
          key: const Key('open-link-child'),
          onPressed: () => _link(context),
          icon: const Icon(Icons.link),
          label: const Text('Tautkan anak'),
        )
      : OutlinedButton.icon(
          key: const Key('open-link-child'),
          onPressed: () => _link(context),
          icon: const Icon(Icons.link),
          label: const Text('Tautkan anak lain'),
        );
}
