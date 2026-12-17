import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../../auth/data/auth_models.dart';
import '../../auth/presentation/auth_cubit.dart';
import '../../auth/presentation/role_labels.dart';
import '../../guardians/presentation/parent_home.dart';
import '../../notifications/presentation/notifications_cubit.dart';

enum _MenuAction { changeSchool, logout }

/// Role-based landing page. Teachers and students can open their weekly
/// schedule; the rest of each role's content arrives in later milestones.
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
          const _NotificationBell(),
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
      body: ResponsiveBody(
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            if (roles.length > 1) ...[
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: SegmentedButton<SchoolRole>(
                  segments: [
                    for (final r in roles)
                      ButtonSegment(value: r, label: Text(r.label)),
                  ],
                  selected: {?role},
                  onSelectionChanged: (s) =>
                      setState(() => _selected = s.first),
                ),
              ),
              const SizedBox(height: 24),
            ],
            if (role != null) _RoleHome(role: role, name: me.name),
          ],
        ),
      ),
    );
  }
}

class _RoleHome extends StatelessWidget {
  const _RoleHome({required this.role, required this.name});

  final SchoolRole role;
  final String name;

  String? get _scheduleLabel => switch (role) {
    SchoolRole.teacher => 'Jadwal mengajar',
    SchoolRole.student => 'Jadwal pelajaran',
    _ => null,
  };

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final (title, icon, note) = switch (role) {
      SchoolRole.teacher => (
        'Beranda Guru',
        Icons.co_present_outlined,
        'Mulai presensi dengan mengetuk mapel di Jadwal mengajar. Buat dan '
            'nilai tugas di menu Tugas, lalu catat nilai di menu Nilai.',
      ),
      SchoolRole.parent => (
        'Beranda Orang Tua',
        Icons.family_restroom_outlined,
        'Pilih anak untuk melihat jadwal, kehadiran, tugas, nilai dan '
            'rapotnya.',
      ),
      SchoolRole.student => (
        'Beranda Siswa',
        Icons.backpack_outlined,
        'Lihat dan kumpulkan tugas di menu Tugas saya; nilai dan rapot ada '
            'di menu Nilai saya dan Rapot.',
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
        if (role == SchoolRole.parent) ...[
          const SizedBox(height: 24),
          const ParentHome(),
        ],
        if (_scheduleLabel case final label?) ...[
          const SizedBox(height: 24),
          FilledButton.icon(
            onPressed: () => context.push(Routes.schedule(role)),
            icon: const Icon(Icons.calendar_month_outlined),
            label: Text(label),
          ),
        ],
        if (role == SchoolRole.teacher) ...[
          const SizedBox(height: 12),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.leaveRequests),
            icon: const Icon(Icons.sick_outlined),
            label: const Text('Surat izin siswa'),
          ),
          const SizedBox(height: 12),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.assignments(role)),
            icon: const Icon(Icons.assignment_outlined),
            label: const Text('Tugas'),
          ),
          const SizedBox(height: 12),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.gradebook),
            icon: const Icon(Icons.grading_outlined),
            label: const Text('Nilai'),
          ),
        ],
        if (role == SchoolRole.student) ...[
          const SizedBox(height: 12),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.assignments(role)),
            icon: const Icon(Icons.assignment_outlined),
            label: const Text('Tugas saya'),
          ),
          const SizedBox(height: 12),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.myGrades),
            icon: const Icon(Icons.grading_outlined),
            label: const Text('Nilai saya'),
          ),
          const SizedBox(height: 12),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.reportCards),
            icon: const Icon(Icons.description_outlined),
            label: const Text('Rapot'),
          ),
          const SizedBox(height: 12),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.attendanceScan),
            icon: const Icon(Icons.qr_code_scanner),
            label: const Text('Pindai QR presensi'),
          ),
          const SizedBox(height: 12),
          OutlinedButton.icon(
            onPressed: () => context.push(Routes.myAttendance),
            icon: const Icon(Icons.fact_check_outlined),
            label: const Text('Kehadiran saya'),
          ),
          const SizedBox(height: 12),
          OutlinedButton.icon(
            onPressed: () => context.push(Routes.leaveRequests),
            icon: const Icon(Icons.sick_outlined),
            label: const Text('Surat izin'),
          ),
        ],
        if (role == SchoolRole.schoolAdmin) ...[
          const SizedBox(height: 24),
          FilledButton.tonalIcon(
            onPressed: () => context.push(Routes.leaveRequests),
            icon: const Icon(Icons.sick_outlined),
            label: const Text('Surat izin'),
          ),
        ],
        const SizedBox(height: 12),
        OutlinedButton.icon(
          onPressed: () => context.push(Routes.announcements),
          icon: const Icon(Icons.campaign_outlined),
          label: const Text('Pengumuman'),
        ),
      ],
    );
  }
}

/// Bell with the unread count of the active school.
class _NotificationBell extends StatelessWidget {
  const _NotificationBell();

  @override
  Widget build(BuildContext context) {
    final unread = context.select<NotificationsCubit, int>(
      (c) => c.state.unreadCount,
    );
    return IconButton(
      tooltip: 'Notifikasi',
      onPressed: () => context.push(Routes.notifications),
      icon: Badge(
        isLabelVisible: unread > 0,
        label: Text(unread > 99 ? '99+' : '$unread'),
        child: const Icon(Icons.notifications_outlined),
      ),
    );
  }
}
