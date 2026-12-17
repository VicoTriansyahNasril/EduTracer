import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../auth/data/auth_models.dart';
import '../../auth/presentation/auth_cubit.dart';
import '../../auth/presentation/role_labels.dart';

enum _MenuAction { changeSchool, logout }

/// Role-based landing page. Each role's real content arrives in later
/// milestones; for now every role gets a placeholder.
class HomePage extends StatefulWidget {
  const HomePage({super.key});

  @override
  State<HomePage> createState() => _HomePageState();
}

class _HomePageState extends State<HomePage> {
  SchoolRole? _selected;

  @override
  Widget build(BuildContext context) {
    final cubit = context.watch<AuthCubit>();
    final me = switch (cubit.state) {
      Authenticated(:final me) => me,
      _ => null,
    };
    if (me == null) return const Scaffold();

    final roles = byPriority(me.roles);
    final role = roles.contains(_selected) ? _selected : roles.firstOrNull;

    return Scaffold(
      appBar: AppBar(
        title: Text(me.activeMembership?.schoolName ?? 'EduTracer'),
        actions: [
          PopupMenuButton<_MenuAction>(
            tooltip: 'Menu',
            onSelected: (action) => switch (action) {
              _MenuAction.changeSchool => cubit.changeSchool(),
              _MenuAction.logout => cubit.logout(),
            },
            itemBuilder: (_) => [
              if (me.memberships.length > 1)
                const PopupMenuItem(
                  value: _MenuAction.changeSchool,
                  child: Text('Ganti sekolah'),
                ),
              const PopupMenuItem(
                value: _MenuAction.logout,
                child: Text('Keluar'),
              ),
            ],
          ),
        ],
      ),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          if (roles.length > 1) ...[
            SegmentedButton<SchoolRole>(
              segments: [
                for (final r in roles)
                  ButtonSegment(value: r, label: Text(r.label)),
              ],
              selected: {?role},
              onSelectionChanged: (s) => setState(() => _selected = s.first),
            ),
            const SizedBox(height: 24),
          ],
          if (role != null) _RoleHome(role: role, name: me.name),
        ],
      ),
    );
  }
}

class _RoleHome extends StatelessWidget {
  const _RoleHome({required this.role, required this.name});

  final SchoolRole role;
  final String name;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final (title, icon, note) = switch (role) {
      SchoolRole.teacher => (
        'Beranda Guru',
        Icons.co_present_outlined,
        'Jadwal mengajar dan absensi kelas akan tampil di sini.',
      ),
      SchoolRole.parent => (
        'Beranda Orang Tua',
        Icons.family_restroom_outlined,
        'Perkembangan dan kehadiran anak akan tampil di sini.',
      ),
      SchoolRole.student => (
        'Beranda Siswa',
        Icons.backpack_outlined,
        'Jadwal pelajaran dan tugas akan tampil di sini.',
      ),
      SchoolRole.schoolAdmin => (
        'Beranda Admin Sekolah',
        Icons.admin_panel_settings_outlined,
        'Kelola sekolah melalui panel admin web.',
      ),
    };
    return Column(
      children: [
        Icon(icon, size: 56, color: theme.colorScheme.primary),
        const SizedBox(height: 12),
        Text(title, style: theme.textTheme.headlineSmall),
        const SizedBox(height: 4),
        Text('Halo, $name', style: theme.textTheme.titleMedium),
        const SizedBox(height: 12),
        Text(note, textAlign: TextAlign.center),
      ],
    );
  }
}
