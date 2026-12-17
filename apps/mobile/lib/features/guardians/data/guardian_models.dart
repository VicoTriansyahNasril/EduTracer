import 'package:equatable/equatable.dart';

/// How a parent is related to a child (`relationship`).
enum Relationship {
  father('father', 'Ayah'),
  mother('mother', 'Ibu'),
  guardian('guardian', 'Wali');

  const Relationship(this.wire, this.label);

  final String wire;
  final String label;

  static Relationship fromWire(String? wire) => values.firstWhere(
    (r) => r.wire == wire,
    orElse: () => Relationship.guardian,
  );
}

/// A child linked to the signed-in parent.
class Child extends Equatable {
  const Child({
    required this.id,
    required this.name,
    required this.relationship,
    this.className,
  });

  factory Child.fromJson(Map<String, Object?> json) {
    final cls = json['class'] as Map<String, Object?>?;
    return Child(
      id: json['id']! as String,
      name: json['name']! as String,
      relationship: Relationship.fromWire(json['relationship'] as String?),
      className: cls?['name'] as String?,
    );
  }

  final String id;
  final String name;
  final Relationship relationship;

  /// Class in the active academic year.
  final String? className;

  @override
  List<Object?> get props => [id, name, relationship, className];
}
