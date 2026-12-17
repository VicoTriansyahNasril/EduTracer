import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';

import '../data/auth_models.dart';
import 'auth_cubit.dart';
import 'role_labels.dart';

class SchoolPickerPage extends StatelessWidget {
  const SchoolPickerPage({super.key});

  @override
  Widget build(BuildContext context) {
    final cubit = context.watch<AuthCubit>();
    final memberships = switch (cubit.state) {
      SchoolSelectionRequired(:final memberships) => memberships,
      _ => const <Membership>[],
    };

    return Scaffold(
      appBar: AppBar(
        title: const Text('Pilih sekolah'),
        actions: [
          IconButton(
            tooltip: 'Keluar',
            icon: const Icon(Icons.logout),
            onPressed: cubit.logout,
          ),
        ],
      ),
      // Keeps the list clear of notches, side insets and the home
      // indicator, and centered on tablets.
      body: ResponsiveBody(
        child: ListView.separated(
          itemCount: memberships.length,
          separatorBuilder: (_, _) => const Divider(height: 1),
          itemBuilder: (context, i) {
            final m = memberships[i];
            return ListTile(
              leading: const Icon(Icons.school_outlined),
              title: Text(m.schoolName),
              subtitle: Text(
                byPriority(m.roles).map((r) => r.label).join(', '),
              ),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => cubit.selectSchool(m.schoolId),
            );
          },
        ),
      ),
    );
  }
}
